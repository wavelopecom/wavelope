//! The AI agents on this machine (`agents.rs`) in the store: each found is a contact, known, in
//! Contacts' Agents (`Contact::agent`); what's sent to one is a question, waiting for its answer
//! (`agent_questions`), which comes in to the question's thread as mail from it. All of it stays
//! here: agents have no records on the server and no cards (`schema.rs`, 35), and what's sent to
//! none but them isn't sent to the server (`Store::send_draft`).

use anyhow::{Context as _, Result};
use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSql, ToSqlOutput, ValueRef};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};

use super::drafts::new_message_id;
use super::{ContactId, Email, EmailId, Incoming, Mailbox, Role, Store, ThreadId};
use crate::address::Address;
use crate::agents::{self, AgentKind, Question};
use crate::format;
use crate::rich::{Rich, Style, TextFormat};

/// As much of a message's text, and of its headers, as an agent is given, in characters; as many
/// of its links; and about as much of a thread, the messages before the one it answers left out
/// from the oldest.
const TEXT: usize = 40_000;
const HEADERS: usize = 20_000;
const LINKS: usize = 200;
const THREAD: usize = 250_000;

/// What I wrote to an agent, not answered yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentQuestion {
    /// The message of mine it's to answer.
    pub email: EmailId,
    pub agent: AgentKind,
    /// Why it didn't answer. None: it's being asked.
    pub error: Option<String>,
}

/// An agent goes into the database as its code, as a mailbox does.
impl ToSql for AgentKind {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(self.code().into())
    }
}

impl FromSql for AgentKind {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let code = value.as_str()?;
        AgentKind::from_code(code)
            .ok_or_else(|| FromSqlError::Other(format!("unknown agent {code}").into()))
    }
}

/// `text`, or as much of its start as `most`, saying so.
fn clipped(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}\n[… the rest is left out]", &text[..end]),
        None => text.to_string(),
    }
}

/// A message's links, with their text, and where each really goes.
fn links(email: &Email) -> Vec<Value> {
    let rich = email.rich.as_deref().and_then(Rich::from_json);
    let Some(rich) = rich else {
        return Vec::new();
    };
    (rich.spans.iter())
        .filter_map(|span| match &span.style {
            Style::Link(url) => Some((rich.text.get(span.range.clone())?, url)),
            _ => None,
        })
        .take(LINKS)
        .map(|(text, url)| json!({"text": text, "goes_to": url}))
        .collect()
}

impl Store {
    /// The agents `found` on this machine are contacts from now on, and those that aren't there
    /// any more aren't, but for those with mail here. Whether that changed anything.
    pub fn set_agents(&self, found: &[AgentKind]) -> Result<bool> {
        self.in_transaction(|store| {
            let mut changed = false;
            for kind in AgentKind::ALL {
                let here = store.agent_contact(kind)?;
                if here.is_none() && found.contains(&kind) {
                    store.add_agent(kind)?;
                    changed = true;
                } else if let Some(id) = here
                    && !found.contains(&kind)
                {
                    changed |= store.connection.execute(
                        "DELETE FROM contacts WHERE id = ?1
                           AND NOT EXISTS (SELECT 1 FROM agent_questions WHERE agent = ?2)
                           AND NOT EXISTS (SELECT 1 FROM contact_addresses a
                                           JOIN emails e ON e.from_address_id = a.id
                                           WHERE a.contact_id = ?1)",
                        params![id, kind],
                    )? > 0;
                }
            }
            Ok(changed)
        })
    }

    /// The contact `kind` is, if it has been found.
    pub fn agent_contact(&self, kind: AgentKind) -> Result<Option<ContactId>> {
        Ok(self
            .connection
            .prepare_cached("SELECT id FROM contacts WHERE agent = ?1")?
            .query_row([kind], |row| row.get(0))
            .optional()?)
    }

    fn add_agent(&self, kind: AgentKind) -> Result<()> {
        // Someone wrote as from there, before there were agents: the address isn't theirs.
        self.connection.execute(
            "UPDATE emails SET from_address_id = NULL
             WHERE from_address_id = (SELECT id FROM contact_addresses WHERE address = ?1)",
            [kind.address()],
        )?;
        self.connection.execute(
            "DELETE FROM contact_addresses WHERE address = ?1",
            [kind.address()],
        )?;
        self.connection.execute(
            "INSERT INTO contacts (name, approved, agent) VALUES (?1, 1, ?2)",
            params![kind.name(), kind],
        )?;
        let id = self.connection.last_insert_rowid();
        self.connection.execute(
            "INSERT INTO contact_addresses (address, contact_id, position) VALUES (?1, ?2, 0)",
            params![kind.address(), id],
        )?;
        Ok(())
    }

    // MARK: Questions

    /// Message `id`, mine, was sent to `agents`: each is to answer it.
    pub(super) fn ask_agents(&self, id: EmailId, agents: &[AgentKind]) -> Result<()> {
        for agent in agents {
            self.connection.execute(
                "INSERT INTO agent_questions (email_id, agent) VALUES (?1, ?2)",
                params![id, agent],
            )?;
        }
        Ok(())
    }

    /// The questions waiting for an answer, oldest first: not those that failed.
    pub fn agent_questions(&self) -> Result<Vec<AgentQuestion>> {
        self.questions("q.error IS NULL AND ?1 IS NULL", None)
    }

    /// The questions in a thread without an answer yet, those that failed too.
    pub fn agent_questions_in(&self, thread: ThreadId) -> Result<Vec<AgentQuestion>> {
        self.questions("e.thread_id = ?1", Some(thread))
    }

    fn questions(&self, which: &str, thread: Option<ThreadId>) -> Result<Vec<AgentQuestion>> {
        let mut statement = self.connection.prepare_cached(&format!(
            "SELECT q.email_id, q.agent, q.error
             FROM agent_questions q JOIN emails e ON e.id = q.email_id
             WHERE {which} ORDER BY q.email_id, q.agent"
        ))?;
        let rows = statement.query_map([thread], |row| {
            Ok(AgentQuestion {
                email: row.get("email_id")?,
                agent: row.get("agent")?,
                error: row.get("error")?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// `agent` is to be asked message `id` again, after it failed. Whether it's still to be
    /// answered.
    pub fn ask_agent_again(&self, id: EmailId, agent: AgentKind) -> Result<bool> {
        Ok(self.connection.execute(
            "UPDATE agent_questions SET error = NULL
             WHERE email_id = ?1 AND agent = ?2",
            params![id, agent],
        )? > 0)
    }

    /// `agent` didn't answer message `id`: why, to be shown under it.
    pub fn agent_failed(&self, id: EmailId, agent: AgentKind, why: &str) -> Result<()> {
        self.connection.execute(
            "UPDATE agent_questions SET error = ?3 WHERE email_id = ?1 AND agent = ?2",
            params![id, agent, why],
        )?;
        Ok(())
    }

    /// `agent`'s answer to message `id`, as HTML: mail from it in the message's thread, which goes
    /// to Sort through from no drawer, the archive or the Trash (as new mail takes it), or from
    /// News's archive to the latest news, and stays where it is anywhere else (Spam I asked
    /// about is still spam). Nothing if it isn't asked any more (the message deleted meanwhile).
    pub fn agent_answered(
        &self,
        id: EmailId,
        agent: AgentKind,
        html: &str,
        at: DateTime<Utc>,
    ) -> Result<Option<EmailId>> {
        self.in_transaction(|store| {
            let asked = store.connection.execute(
                "DELETE FROM agent_questions WHERE email_id = ?1 AND agent = ?2",
                params![id, agent],
            )?;
            let Some(question) = store.email(id)?.filter(|_| asked > 0) else {
                return Ok(None);
            };
            if store.agent_contact(agent)?.is_none() {
                store.add_agent(agent)?;
            }
            let from = Address::new(agent.name(), agent.address());
            let sender = store.sender(&from.email)?.context("the agent is gone")?;
            let thread = question.thread_id;
            let place = store.thread_state(thread)?.context("the thread is gone")?;
            let to = match place.mailbox {
                None | Some(Mailbox::Archive | Mailbox::Trash) => Some(Mailbox::Inbox),
                Some(Mailbox::NewsArchive) => Some(Mailbox::News),
                Some(_) => None,
            };
            let message_id = new_message_id(&from.email, id, at);
            let answer = store.insert_row(
                &Incoming {
                    jmap_id: None,
                    bcc: "",
                    mailbox: Mailbox::Inbox,
                    thread: Some(thread),
                    seen: false,
                    from,
                    reply_to: "",
                    to: &question.from.header(),
                    cc: "",
                    subject: &format::reply_subject(&question.subject),
                    text: "",
                    html,
                    format: TextFormat::default(),
                    remote_images: 0,
                    // After what it answers, whatever the clock has done since.
                    received_at: at.max(question.received_at),
                    message_id: Some(&message_id),
                    references: &store.references_after(id)?,
                },
                thread,
                Role::Received,
                Some(sender.address_id),
            )?;
            if let Some(to) = to {
                store.file_into(thread, answer, to, to, true)?;
            }
            Ok(Some(answer))
        })
    }

    // MARK: What it's told

    /// Draft `id` forwards message `original`, which an agent it's sent to is given as it came.
    pub fn set_forward_of(&self, id: EmailId, original: EmailId) -> Result<()> {
        self.connection.execute(
            "UPDATE emails SET forward_of = (SELECT id FROM emails WHERE id = ?2) WHERE id = ?1",
            params![id, original],
        )?;
        Ok(())
    }

    /// The message that `id` forwards, if it's still here.
    pub fn forward_of(&self, id: EmailId) -> Result<Option<EmailId>> {
        let original = self
            .connection
            .prepare_cached("SELECT forward_of FROM emails WHERE id = ?1")?
            .query_row([id], |row| row.get(0))
            .optional()?;
        Ok(original.flatten())
    }

    /// What `agent` is asked with message `id`: it, and the thread up to it. `None` if it isn't
    /// asked it any more.
    pub fn agent_question(&self, id: EmailId, agent: AgentKind) -> Result<Option<Question>> {
        let asked: bool = self.connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM agent_questions WHERE email_id = ?1 AND agent = ?2)",
            params![id, agent],
            |row| row.get(0),
        )?;
        let Some(question) = self.email(id)?.filter(|_| asked) else {
            return Ok(None);
        };
        let mut thread = Vec::new();
        let (mut length, mut left_out) = (0, 0);
        let mut emails = self.thread_emails(question.thread_id)?;
        emails.retain(|email| (email.received_at, email.id) <= (question.received_at, id));
        for email in emails.iter().rev() {
            if left_out == 0 {
                let mut told = self.told(email, agent)?;
                if let Some(original) = self.forward_of(email.id)?
                    && email.is_outgoing()
                    && let Some(original) = self.email(original)?
                {
                    told["forwards"] = self.told(&original, agent)?;
                }
                length += told.to_string().len();
                if email.id == id || length <= THREAD {
                    thread.push(told);
                    continue;
                }
            }
            left_out += 1;
        }
        thread.reverse();
        let mail = json!({
            "now": Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
            "answer": id.0,
            "earlier_messages_left_out": left_out,
            "thread": thread,
        });
        Ok(Some(Question {
            instructions: agents::instructions(agent, &question.from.name),
            mail: serde_json::to_string_pretty(&mail)?,
        }))
    }

    /// A message as `agent` is told of it.
    fn told(&self, email: &Email, agent: AgentKind) -> Result<Value> {
        let sender = self.sender_of(email.id)?;
        // Mail that came in from an address of mine isn't mine: anyone can write it on theirs.
        let written_by = match sender.as_ref().and_then(|sender| sender.agent) {
            _ if email.is_outgoing() => "user",
            Some(kind) if kind == agent => "you",
            Some(_) => "another agent",
            None => "someone else",
        };
        let attachments: Vec<Value> = (email.attachments.iter())
            .map(|file| json!({"name": file.name, "type": file.mime_type, "bytes": file.size}))
            .collect();
        let mut told = json!({
            "id": email.id.0,
            "written_by": written_by,
            "from": email.from.header(),
            "to": email.to,
            "cc": email.cc,
            "date": email.received_at.to_rfc3339_opts(SecondsFormat::Secs, true),
            "subject": email.subject,
            "text": clipped(&email.body, TEXT),
            "links": links(email),
            "attachments": attachments,
        });
        if written_by == "someone else" {
            let headers: Option<String> = self.connection.query_row(
                "SELECT headers FROM emails WHERE id = ?1",
                [email.id],
                |row| row.get(0),
            )?;
            told["reply_to"] = json!(email.reply_to);
            told["headers"] = match headers {
                Some(headers) => json!(clipped(&headers, HEADERS)),
                None => json!("[not here: they can't be checked]"),
            };
            told["app_knows"] = json!({
                "sender_is": match &sender {
                    Some(sender) if sender.me => "an address of the user's own",
                    Some(sender) if sender.blocked => "blocked by the user",
                    Some(sender) if sender.approved => "a contact the user approved",
                    Some(sender) if sender.spam => "a spammer, by the user or the server",
                    Some(_) => "new to the user, not approved",
                    None => "unknown",
                },
                "first_mail_from_sender": sender.as_ref()
                    .and_then(|sender| sender.first_seen_at)
                    .map(|at| at.to_rfc3339_opts(SecondsFormat::Secs, true)),
                "in_spam": email.thread_mailbox == Some(Mailbox::Junk),
                "may_not_be_from_that_sender": self.doubt(email).is_some(),
            });
        }
        Ok(told)
    }
}

#[cfg(test)]
mod tests;
