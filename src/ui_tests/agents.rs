//! The AI agents on this Mac (`agents.rs`), found and answering as the scenario says: none is run
//! off screen (the VM's scenario runs stand-ins). Contacts' Agents (⇧F), empty and then with
//! Claude and Codex, each its mark for a picture; an agent's page, with nothing to approve, block
//! or edit; `i`, `e` and `m` leaving them alone. A message forwarded to Claude, picked by name:
//! its pill in the rainbow's colors, the line under what's sent saying it's waited for, and for
//! how long; an answer that failed, Try again, and the answer in the thread, in the inbox. What's
//! sent to an agent alone never goes to the server.

use std::time::Duration;

use super::{Checked, MAIL, Ui};
use crate::agents::AgentKind::{Claude, Codex};

pub fn run(ui: &mut Ui) -> Checked {
    let ms = Duration::from_millis;
    let contact_of = |ui: &Ui, code: &str| -> String {
        ui.sql(&format!("select id from contacts where agent = '{code}'"))
    };

    ui.step("⇧F in Contacts: Agents, empty till they're found");
    ui.key_logs("$", "⇧4 shows the contacts", "showed tab contacts")?;
    ui.key_logs("shift-f", "⇧F: Agents", "showed drawer agents")?;
    ui.wait(ms(600));
    ui.shot("agents-none");
    ui.log_mark();
    ui.find_agents(&[Claude, Codex]);
    let found = ui.log_since("found agents claude, codex");
    ui.check("Claude and Codex found", found)?;
    let (claude, codex) = (contact_of(ui, "claude"), contact_of(ui, "codex"));
    let listed = ui.log_since(&format!("selected contact {claude}"));
    ui.check("listed as they're found, Claude first", listed)?;
    let counted = ui.log_since("drawer agents holds 2");
    ui.check("their drawer counts them", counted)?;
    ui.wait(ms(600));
    ui.shot("agents");

    ui.step("They're as they were found: not edited, blocked or merged");
    ui.log_mark();
    ui.key("i");
    ui.key("e");
    ui.key("2 m");
    ui.wait(ms(300));
    let refused = ui.log_since(&format!("refused merging contact {claude}"));
    ui.check("m merges nothing", refused)?;
    let kept = ui.sql("select count(*) from contacts where agent is not null and not blocked");
    ui.equals("both still there, neither blocked", kept.as_str(), "2")?;
    ui.key_logs(
        "enter",
        "Return opens Claude's page",
        &format!("showed contact {claude}"),
    )?;
    ui.wait(ms(600));
    ui.shot("claude-page");
    let buttons = [
        "approve contact button",
        "block contact button",
        "edit contact button",
    ]
    .iter()
    .any(|button| ui.at(button).is_some());
    ui.check("nothing to approve, block or edit on it", !buttons)?;

    ui.step("A message forwarded to Claude, picked by its name");
    let lookalike = ui.id_of("Invoice overdue - action required");
    ui.key_logs("!", "⇧1: the inbox", "showed tab inbox")?;
    ui.key("shift-x g");
    for _ in 0..20 {
        if ui.selected() == Some(lookalike) {
            break;
        }
        ui.key("j");
    }
    ui.key_logs(
        "enter",
        "a lookalike's invoice, in Spam, opened",
        &format!("opened email {lookalike}"),
    )?;
    ui.wait(ms(500));
    ui.key_logs("f", "f forwards it", "opened compose (Forward")?;
    ui.wait(ms(500));
    ui.log_mark();
    ui.type_text("cla");
    let suggested = ui.log_since("suggested for \"cla\": claude@agents.invalid");
    ui.check("cla: Claude suggested", suggested)?;
    ui.wait(ms(300));
    ui.shot("suggested");
    ui.key("tab");
    ui.wait(ms(300));
    let pill = ui
        .at("picture on pill claude@agents.invalid in to")
        .is_some();
    ui.check("a pill with its mark", pill)?;
    ui.key("tab tab");
    ui.type_text("Do you think this is legit?");
    ui.wait(ms(1000));
    ui.shot("forward-to-claude");
    let draft = ui.sql(&format!(
        "select id from {MAIL} where mailbox = 'drafts' order by id desc limit 1"
    ));
    let original = ui.sql(&format!("select forward_of from emails where id = {draft}"));
    ui.equals(
        "the draft knows which message it forwards",
        original,
        lookalike.to_string(),
    )?;
    let id: i64 = draft.parse().unwrap();
    ui.key_logs("cmd-enter", "⌘Return sends it", &format!("sent email {id}"))?;
    let asked = ui.log_since(&format!("asking claude about email {id}"));
    ui.check("Claude is asked", asked)?;
    let queued = ui.sql(&format!(
        "select count(*) from pending_changes where email_id = {id}"
    ));
    ui.equals("nothing of it goes to the server", queued.as_str(), "0")?;

    ui.step("What's sent says who it waits for, and for how long");
    ui.key_logs("@", "⇧2: Writings, on Sent", "showed tab sent")?;
    ui.key_logs(
        "enter",
        "the message to Claude opened",
        &format!("opened email {id}"),
    )?;
    ui.wait(ms(3200));
    // Down to the page's end: in a window as low as CI's, the line's under the drawers.
    let middle = (ui.width() / 2, ui.height() / 2);
    ui.scroll(middle, -200, 5, 20);
    ui.wait(ms(1200));
    let waiting = format!("waiting for claude under email {id}: ");
    let seconds = |ui: &Ui| -> Option<u32> {
        (ui.lines_since().iter().rev())
            .find_map(|line| line.strip_prefix(&waiting)?.split(' ').next()?.parse().ok())
    };
    let first = seconds(ui);
    ui.check("the line under it, with its seconds", first.is_some())?;
    ui.shot("waiting");
    ui.wait(ms(2000));
    let later = seconds(ui);
    ui.check(
        &format!("the seconds count up ({first:?}, then {later:?})"),
        later.zip(first).is_some_and(|(later, first)| later > first),
    )?;

    ui.step("It fails: why, and Try again");
    ui.log_mark();
    ui.agent_answers(id, Claude, Err("Claude didn't answer: Not logged in"));
    ui.wait(ms(300));
    let again = ui.at_since(&format!("ask claude again button of email {id}"));
    ui.check("Try again under it", again.is_some())?;
    let drawers = ui.at("drawer sent").expect("Sent's drawer").1;
    let clear = again.is_some_and(|again| again.1 < drawers - 20);
    ui.check(
        &format!("clear of the drawers ({again:?}, over {drawers})"),
        clear,
    )?;
    ui.shot("failed");
    ui.log_mark();
    ui.click(again.unwrap());
    let asked = ui.log_since(&format!("asking claude about email {id}"));
    ui.check("a click asks it again", asked)?;

    ui.step("The answer: in the thread, unread in the inbox");
    ui.log_mark();
    let answer = "<p>No. The sender's domain isn't the company's.</p>";
    ui.agent_answers(id, Claude, Ok(answer));
    ui.wait(ms(500));
    let answered = ui.log_since(&format!("claude answered email {id} with email "));
    ui.check("Claude answered", answered)?;
    let left = ui.sql("select count(*) from agent_questions");
    ui.equals("nothing's waited for", left.as_str(), "0")?;
    let filed = ui.sql(&format!(
        "select mailbox from {MAIL} where from_address = 'claude@agents.invalid' and \
         thread_id = (select thread_id from emails where id = {id})"
    ));
    ui.equals("its answer in the inbox", filed.as_str(), "inbox")?;
    let answer = ui.sql("select max(id) from emails");
    let badge = |ui: &Ui, id: &str| ui.at(&format!("AI badge of email {id}")).is_some();
    ui.check("AI after its name, beside its answer", badge(ui, &answer))?;
    ui.check("none after mine", !badge(ui, &id.to_string()))?;
    ui.scroll(middle, -200, 5, 20);
    ui.wait(ms(1200));
    ui.shot("answered");
    ui.check("Codex wasn't asked", !ui.log_has("asking codex"))?;
    ui.check("and is still a contact", contact_of(ui, "codex") == codex)
}
