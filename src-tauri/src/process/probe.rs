use super::*;
use tokio::{io::AsyncReadExt, process::Command};

const PROBE_TIME: Duration = Duration::from_secs(5);
const MAX_OUTPUT: u64 = 128 * 1024;

pub(crate) fn run(program: &Path, args: &[&str]) -> Option<String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    let result = runtime.block_on(execute(program, args, PROBE_TIME));
    if result.is_none() {
        warn!(path=%program.display(),"工具链版本探测超时或执行失败");
    }
    result
}

async fn execute(program: &Path, args: &[&str], timeout: Duration) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(platform::CREATE_NO_WINDOW | platform::CREATE_SUSPENDED);
    #[cfg(unix)]
    cmd.process_group(0);
    let mut child = cmd.spawn().ok()?;
    let tree = ProcessTreeHandle::create_and_assign(&child).ok()?;
    let mut stdout = child.stdout.take()?.take(MAX_OUTPUT);
    let mut stderr = child.stderr.take()?.take(MAX_OUTPUT);
    let mut output = Vec::new();
    let mut errors = Vec::new();
    let result = tokio::time::timeout(timeout, async {
        tokio::try_join!(
            child.wait(),
            stdout.read_to_end(&mut output),
            stderr.read_to_end(&mut errors)
        )
    })
    .await;
    tree.terminate_tree();
    if !matches!(result,Ok(Ok((status,_,_))) if status.success()) {
        let _ = child.wait().await;
        return None;
    }
    output.push(b'\n');
    output.extend(errors);
    Some(decode_output_bytes(&output))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn hung_version_command_is_stopped_and_next_probe_works() {
        #[cfg(windows)]
        let (exe, hang_args, ok_args): (&Path, &[&str], &[&str]) = (
            Path::new("cmd.exe"),
            &["/D", "/C", "ping -n 30 127.0.0.1"],
            &["/D", "/C", "echo v21"],
        );
        #[cfg(not(windows))]
        let (exe, hang_args, ok_args): (&Path, &[&str], &[&str]) = (
            Path::new("/bin/sh"),
            &["-c", "sleep 30"],
            &["-c", "echo v21"],
        );
        let start = Instant::now();
        assert!(execute(exe, hang_args, Duration::from_millis(250))
            .await
            .is_none());
        assert!(start.elapsed() < PROBE_TIME);
        assert_eq!(
            execute(exe, ok_args, PROBE_TIME).await.unwrap().trim(),
            "v21"
        );
    }
}
