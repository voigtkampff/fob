use super::ProcessInfo;
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::Path;

#[derive(Debug, Default)]
pub(super) struct AppGroups {
    #[cfg(windows)]
    app_ids: HashMap<(u32, u64), Option<String>>,
}

#[derive(Default)]
struct Member<'a> {
    pid: u32,
    parent: u32,
    born: u64,
    session: Option<u32>,
    name: &'a str,
    exe: Option<&'a Path>,
    app_id: Option<&'a str>,
    args: &'a [OsString],
}

impl AppGroups {
    pub fn assign(&mut self, sys: &sysinfo::System, processes: &mut [ProcessInfo]) {
        #[cfg(windows)]
        let mut previous = std::mem::take(&mut self.app_ids);
        #[cfg(windows)]
        for process in processes.iter() {
            if let Some(born) = creation_time(process) {
                let key = (process.pid, born);
                let id = previous.remove(&key).unwrap_or_else(|| app_id(key));
                self.app_ids.insert(key, id);
            }
        }
        let mut members = Vec::with_capacity(processes.len());
        for info in processes.iter() {
            let Some(process) = sys.process(sysinfo::Pid::from_u32(info.pid)) else {
                continue;
            };
            #[cfg(windows)]
            let born = creation_time(info).unwrap_or_default();
            #[cfg(not(windows))]
            let born = info.start_time;
            members.push(Member {
                pid: info.pid,
                parent: info.ppid,
                born,
                session: info.session_id,
                name: &info.name,
                exe: process.exe(),
                #[cfg(windows)]
                app_id: self
                    .app_ids
                    .get(&(info.pid, born))
                    .and_then(Option::as_deref),
                #[cfg(not(windows))]
                app_id: None,
                args: process.cmd(),
            });
        }
        let roots = resolve(&mut members);
        for info in processes {
            info.app_root_pid = roots.get(&info.pid).copied().unwrap_or(info.pid);
        }
    }
}

#[cfg(windows)]
fn creation_time(process: &ProcessInfo) -> Option<u64> {
    process.environment_id.as_deref()?.parse().ok()
}

#[cfg(windows)]
fn app_id((pid, born): (u32, u64)) -> Option<String> {
    use super::cpu_rates::{open_process, process_times};
    use windows::core::PWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::Storage::Packaging::Appx::{
        GetApplicationUserModelId, APPLICATION_USER_MODEL_ID_MAX_LENGTH,
    };
    let handle = open_process(pid)?;
    if process_times(*handle)?.created != born {
        return None;
    }
    let mut buf = [0u16; APPLICATION_USER_MODEL_ID_MAX_LENGTH as usize + 1];
    let mut len = buf.len() as u32;
    let result =
        unsafe { GetApplicationUserModelId(*handle, &mut len, Some(PWSTR(buf.as_mut_ptr()))) };
    if result != ERROR_SUCCESS || len < 2 {
        return None;
    }
    String::from_utf16(buf.get(..len as usize - 1)?).ok()
}

fn is_webview(process: &Member<'_>) -> bool {
    process.name.eq_ignore_ascii_case("msedgewebview2.exe")
}

fn helper_of(child: &Member<'_>, parent: &Member<'_>) -> bool {
    if child.born == 0
        || parent.born == 0
        || parent.born > child.born
        || child.session.is_none()
        || child.session != parent.session
        || matches!((child.app_id, parent.app_id), (Some(a), Some(b)) if a != b)
    {
        return false;
    }
    let mut args = child.args.iter().skip(1).filter_map(|arg| arg.to_str());
    if is_webview(child) && !is_webview(parent) {
        return args.any(|arg| {
            arg.strip_prefix("--webview-exe-name=")
                .is_some_and(|host| host.eq_ignore_ascii_case(parent.name))
        });
    }
    let same_image = child.exe.zip(parent.exe).is_some_and(|(a, b)| a == b);
    same_image
        && args.any(|arg| {
            matches!(
                arg,
                "--type=renderer"
                    | "--type=gpu-process"
                    | "--type=utility"
                    | "--type=crashpad-handler"
                    | "--type=zygote"
                    | "--type=broker"
                    | "--type=plugin"
                    | "-contentproc"
            )
        })
}

fn resolve(members: &mut [Member<'_>]) -> HashMap<u32, u32> {
    members.sort_unstable_by_key(|member| (member.born, member.pid));
    let mut seen: HashMap<u32, &Member<'_>> = HashMap::new();
    let mut apps = HashMap::new();
    let mut roots = HashMap::new();
    for member in members.iter() {
        let parent = seen.get(&member.parent).copied();
        let host = parent
            .filter(|parent| helper_of(member, parent))
            .and_then(|parent| roots.get(&parent.pid).copied());
        let root = if let Some(host) = host {
            host
        } else if let Some(key) = member
            .session
            .zip(member.app_id)
            .filter(|_| !is_webview(member))
        {
            *apps.entry(key).or_insert(member.pid)
        } else {
            member.pid
        };
        roots.insert(member.pid, root);
        seen.insert(member.pid, member);
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn owned_args(args: &[&str]) -> &'static [OsString] {
        Box::leak(
            args.iter()
                .map(OsString::from)
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        )
    }
    fn owned_path(path: &str) -> &'static Path {
        Box::leak(PathBuf::from(path).into_boxed_path())
    }
    fn member(
        pid: u32,
        parent: u32,
        born: u64,
        name: &'static str,
        exe: Option<&'static Path>,
        app_id: Option<&'static str>,
        args: &'static [OsString],
    ) -> Member<'static> {
        Member {
            pid,
            parent,
            born,
            session: Some(1),
            name,
            exe,
            app_id,
            args,
        }
    }
    fn roots(members: &mut Vec<Member<'_>>) -> HashMap<u32, u32> {
        let result = resolve(members);
        assert_eq!(result.len(), members.len(), "every process is counted once");
        result
    }

    #[test]
    fn browser_helpers_join_their_parent_app() {
        let chrome = owned_path("C:/Chrome/chrome.exe");
        let mut members = vec![
            member(
                100,
                1,
                10,
                "chrome.exe",
                Some(chrome),
                None,
                owned_args(&["chrome.exe"]),
            ),
            member(
                101,
                100,
                20,
                "chrome.exe",
                Some(chrome),
                None,
                owned_args(&["chrome.exe", "--type=renderer"]),
            ),
            member(
                102,
                100,
                30,
                "chrome.exe",
                Some(chrome),
                None,
                owned_args(&["chrome.exe", "--type=gpu-process"]),
            ),
            member(
                103,
                100,
                40,
                "chrome.exe",
                Some(chrome),
                None,
                owned_args(&["chrome.exe", "--something-else"]),
            ),
            member(
                200,
                1,
                50,
                "code.exe",
                Some(owned_path("C:/Code/code.exe")),
                None,
                owned_args(&["code.exe"]),
            ),
            member(
                201,
                200,
                60,
                "code.exe",
                Some(owned_path("C:/Code/code.exe")),
                None,
                owned_args(&["code.exe", "--type=utility"]),
            ),
        ];
        let result = roots(&mut members);
        assert_eq!(result[&101], 100);
        assert_eq!(result[&102], 100);
        assert_eq!(result[&103], 103, "unknown child args stay separate");
        assert_eq!(
            result[&201], 200,
            "a different app's helpers group under their own parent"
        );
    }

    #[test]
    fn webview_helpers_join_the_host_named_in_their_arguments() {
        let webview = owned_path("C:/Windows/msedgewebview2.exe");
        let mut members = vec![
            member(
                300,
                1,
                10,
                "myapp.exe",
                Some(owned_path("C:/App/myapp.exe")),
                None,
                owned_args(&["myapp.exe"]),
            ),
            member(
                301,
                300,
                20,
                "msedgewebview2.exe",
                Some(webview),
                None,
                owned_args(&["msedgewebview2.exe", "--webview-exe-name=myapp.exe"]),
            ),
            member(
                302,
                301,
                30,
                "msedgewebview2.exe",
                Some(webview),
                None,
                owned_args(&["msedgewebview2.exe", "--type=renderer"]),
            ),
            member(
                400,
                1,
                40,
                "other.exe",
                Some(owned_path("C:/Other/other.exe")),
                None,
                owned_args(&["other.exe"]),
            ),
            member(
                401,
                400,
                50,
                "msedgewebview2.exe",
                Some(webview),
                None,
                owned_args(&["msedgewebview2.exe", "--webview-exe-name=myapp.exe"]),
            ),
        ];
        let result = roots(&mut members);
        assert_eq!(result[&301], 300);
        assert_eq!(
            result[&302], 300,
            "the helper's own children follow the host"
        );
        assert_eq!(
            result[&401], 401,
            "a helper whose host argument names another app stays separate"
        );
    }

    #[test]
    fn packaged_apps_group_by_app_user_model_id() {
        let mut members = vec![
            member(
                500,
                1,
                10,
                "calc.exe",
                None,
                Some("Microsoft.WindowsCalculator_8wekyb3d8bbw!App"),
                owned_args(&["calc.exe"]),
            ),
            member(
                501,
                500,
                20,
                "calc.exe",
                None,
                Some("Microsoft.WindowsCalculator_8wekyb3d8bbw!App"),
                owned_args(&["calc.exe", "--child"]),
            ),
            member(
                600,
                1,
                30,
                "notepad.exe",
                None,
                Some("Microsoft.WindowsNotepad_8wekyb3d8bbw!App"),
                owned_args(&["notepad.exe"]),
            ),
            // A WebView2 helper carrying an AUMID is not merged by AUMID alone.
            member(
                601,
                600,
                40,
                "msedgewebview2.exe",
                Some(owned_path("C:/Windows/msedgewebview2.exe")),
                Some("Microsoft.WindowsNotepad_8wekyb3d8bbw!App"),
                owned_args(&["msedgewebview2.exe"]),
            ),
        ];
        let result = roots(&mut members);
        assert_eq!(result[&501], 500);
        assert_eq!(result[&600], 600);
        assert_eq!(
            result[&601], 601,
            "helpers need their host arguments, not just an AUMID"
        );
    }

    #[test]
    fn conservative_fallbacks_keep_ambiguities_separate() {
        let chrome = owned_path("C:/Chrome/chrome.exe");
        let mut members = vec![
            // Child born before its parent: not a helper, listed separately.
            member(
                701,
                700,
                5,
                "chrome.exe",
                Some(chrome),
                None,
                owned_args(&["chrome.exe", "--type=renderer"]),
            ),
            member(
                700,
                1,
                50,
                "chrome.exe",
                Some(chrome),
                None,
                owned_args(&["chrome.exe"]),
            ),
            // AUMID grouping needs both processes in the same session.
            member(
                800,
                1,
                60,
                "app.exe",
                None,
                Some("App!Main"),
                owned_args(&["app.exe"]),
            ),
            member(
                801,
                1,
                70,
                "app.exe",
                None,
                Some("App!Main"),
                owned_args(&["app.exe"]),
            ),
        ];
        members[3].session = Some(2);
        let result = roots(&mut members);
        assert_eq!(
            result[&701], 701,
            "born-before-parent helpers are not absorbed"
        );
        assert_eq!(result[&800], 800);
        assert_eq!(
            result[&801], 801,
            "same AUMID in another session stays separate"
        );
    }
}
