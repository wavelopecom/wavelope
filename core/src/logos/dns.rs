//! The TXT records at a name, asked of macOS's resolver (`dns_sd.h`, in the system's library): it
//! goes by the Mac's own DNS settings, a VPN's too, keeps answers as long as they last, and tells
//! a name with no records from one that couldn't be asked for.

use std::time::Duration;

/// How long a name is waited for.
#[cfg(target_os = "macos")]
const WAIT: Duration = Duration::from_secs(8);

/// The TXT records at `name`, each its strings run together: none, if it has none. An error if
/// that couldn't be found out.
#[cfg(target_os = "macos")]
pub fn txt(name: &str) -> anyhow::Result<Vec<String>> {
    system::txt(name, WAIT)
}

#[cfg(not(target_os = "macos"))]
pub fn txt(_: &str) -> anyhow::Result<Vec<String>> {
    anyhow::bail!("DNS records are only asked for on a Mac")
}

/// A TXT record's strings (each its length, then its bytes) run together.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn text(mut data: &[u8]) -> String {
    let mut text = Vec::with_capacity(data.len());
    while let Some((&length, rest)) = data.split_first() {
        let (string, after) = rest.split_at(rest.len().min(usize::from(length)));
        text.extend_from_slice(string);
        data = after;
    }
    String::from_utf8_lossy(&text).into_owned()
}

#[cfg(target_os = "macos")]
mod system {
    use std::ffi::{CString, c_char, c_int, c_void};
    use std::time::{Duration, Instant};

    use anyhow::{Context as _, Result, bail};

    type Ref = *mut c_void;
    type Reply = extern "C" fn(
        Ref,
        u32,
        u32,
        i32,
        *const c_char,
        u16,
        u16,
        u16,
        *const c_void,
        u32,
        *mut c_void,
    );

    unsafe extern "C" {
        fn DNSServiceQueryRecord(
            service: *mut Ref,
            flags: u32,
            interface: u32,
            name: *const c_char,
            kind: u16,
            class: u16,
            reply: Reply,
            context: *mut c_void,
        ) -> i32;
        fn DNSServiceRefSockFD(service: Ref) -> c_int;
        fn DNSServiceProcessResult(service: Ref) -> i32;
        fn DNSServiceRefDeallocate(service: Ref);
    }

    /// kDNSServiceFlagsMoreComing, …Add, and …ReturnIntermediates: without that one, a name with
    /// no records is never answered.
    const MORE_COMING: u32 = 0x1;
    const ADD: u32 = 0x2;
    const RETURN_INTERMEDIATES: u32 = 0x1000;
    /// kDNSServiceErr_NoSuchName and …NoSuchRecord.
    const NONE: [i32; 2] = [-65538, -65554];
    const TXT: u16 = 16;
    const INTERNET: u16 = 1;

    /// What's been answered so far.
    #[derive(Default)]
    struct Answer {
        texts: Vec<String>,
        /// All of it's here, or an error.
        done: Option<i32>,
    }

    extern "C" fn reply(
        _: Ref,
        flags: u32,
        _: u32,
        error: i32,
        _: *const c_char,
        kind: u16,
        _: u16,
        length: u16,
        data: *const c_void,
        _: u32,
        context: *mut c_void,
    ) {
        // SAFETY: `context` is the `Answer` that `txt` waits with, on this thread, as
        // `DNSServiceProcessResult` calls this.
        let answer = unsafe { &mut *context.cast::<Answer>() };
        if error != 0 {
            answer.done = Some(error);
            return;
        }
        // An alias on the way to them (CNAME) is passed over.
        if kind != TXT {
            return;
        }
        if flags & ADD != 0 && !data.is_null() {
            // SAFETY: a record's data is `length` bytes, for as long as this call.
            let data = unsafe { std::slice::from_raw_parts(data.cast(), usize::from(length)) };
            answer.texts.push(super::text(data));
        }
        if flags & MORE_COMING == 0 {
            answer.done = Some(0);
        }
    }

    /// A question to the resolver, taken back as it's dropped.
    struct Question(Ref);

    impl Drop for Question {
        fn drop(&mut self) {
            // SAFETY: made by `DNSServiceQueryRecord`, and let go of once.
            unsafe { DNSServiceRefDeallocate(self.0) };
        }
    }

    #[allow(clippy::disallowed_methods)] // Real time: it's the network, and nothing on screen.
    pub fn txt(name: &str, wait: Duration) -> Result<Vec<String>> {
        // Its last dot: the whole name, no search domain tried after it.
        let full = CString::new(format!("{name}.")).context("a name with a zero in it")?;
        let mut answer = Answer::default();
        let context: *mut Answer = &mut answer;
        let mut service: Ref = std::ptr::null_mut();
        // SAFETY: `full` and `answer` outlive the question, which is dropped before either.
        let error = unsafe {
            DNSServiceQueryRecord(
                &mut service,
                RETURN_INTERMEDIATES,
                0,
                full.as_ptr(),
                TXT,
                INTERNET,
                reply,
                context.cast(),
            )
        };
        if error != 0 {
            bail!("couldn't ask DNS for {name} (error {error})");
        }
        let question = Question(service);
        let until = Instant::now() + wait;
        // SAFETY: the question's socket, open until it's dropped.
        let socket = unsafe { DNSServiceRefSockFD(question.0) };
        // SAFETY (each read of `context`): nothing writes to it but `reply`, called on this
        // thread within `DNSServiceProcessResult`.
        while unsafe { (*context).done }.is_none() {
            let left = until.saturating_duration_since(Instant::now());
            let mut waited = libc::pollfd {
                fd: socket,
                events: libc::POLLIN,
                revents: 0,
            };
            let milliseconds = left.as_millis() as c_int;
            // SAFETY: one `pollfd`, ours.
            let ready = unsafe { libc::poll(&mut waited, 1, milliseconds) };
            if ready < 0 {
                let error = std::io::Error::last_os_error();
                if error.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error).context("waiting for DNS");
            }
            if ready == 0 {
                bail!("DNS didn't answer for {name}");
            }
            // SAFETY: the question's still ours, and there's something to read.
            let error = unsafe { DNSServiceProcessResult(question.0) };
            if error != 0 {
                bail!("DNS stopped answering for {name} (error {error})");
            }
        }
        drop(question);
        match answer.done {
            Some(0) => Ok(answer.texts),
            Some(error) if NONE.contains(&error) => Ok(answer.texts),
            error => bail!(
                "DNS has no answer for {name} (error {})",
                error.unwrap_or(0)
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_records_strings_are_run_together() {
        assert_eq!(super::text(b"\x05v=BIM\x03I1;"), "v=BIMI1;");
        assert_eq!(super::text(b""), "");
        // One cut short: what there is.
        assert_eq!(super::text(b"\x09abc"), "abc");
    }
}
