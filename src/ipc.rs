use super::*;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::time::{Duration, timeout};

#[cfg(windows)]
mod platform {
    use super::*;
    use std::{os::windows::ffi::OsStrExt, ptr::null_mut};
    use tokio::net::windows::named_pipe::*;
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::{
            Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW,
            SECURITY_ATTRIBUTES,
        },
        Storage::FileSystem::CreateDirectoryW,
    };
    fn restricted<T>(
        f: impl FnOnce(&mut SECURITY_ATTRIBUTES) -> std::io::Result<T>,
    ) -> std::io::Result<T> {
        let mut sd = null_mut();
        // Protected DACL, owner rights only, inherited by profile files and directories.
        let s: Vec<_> = "D:P(A;OICI;GA;;;OW)\0".encode_utf16().collect();
        unsafe {
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                s.as_ptr(),
                1,
                &mut sd,
                null_mut(),
            ) == 0
            {
                return Err(std::io::Error::last_os_error());
            }
            let result = f(&mut SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd,
                bInheritHandle: 0,
            });
            LocalFree(sd);
            result
        }
    }
    pub(crate) fn new_home(home: &Path) -> Result<()> {
        let name: Vec<_> = home.as_os_str().encode_wide().chain([0]).collect();
        restricted(|sa| unsafe {
            if CreateDirectoryW(name.as_ptr(), sa) == 0 {
                Err(std::io::Error::last_os_error())
            } else {
                Ok(())
            }
        })?;
        std::fs::write(home.join("pipe"), hex::encode(random()))?;
        Ok(())
    }
    fn name(home: &Path) -> Result<String> {
        let token = std::fs::read_to_string(home.join("pipe"))?;
        ensure!(token.len() == 64 && hex::decode(&token).is_ok());
        Ok(format!(r"\\.\pipe\kinlink-{token}"))
    }
    pub(super) async fn connect(home: &Path) -> Result<NamedPipeClient> {
        Ok(ClientOptions::new().open(name(home)?)?)
    }
    pub(crate) async fn listen(home: &Path, ep: Endpoint, state: Shared) -> Result<()> {
        let path = name(home)?;
        let make = |first| {
            restricted(|sa| unsafe {
                ServerOptions::new()
                    .first_pipe_instance(first)
                    .reject_remote_clients(true)
                    .create_with_security_attributes_raw(&path, std::ptr::from_mut(sa).cast())
            })
        };
        let mut server = make(true)?;
        loop {
            server.connect().await?;
            let client = server;
            server = make(false)?;
            handle(client, ep.clone(), state.clone());
        }
    }
}
#[cfg(unix)]
mod platform {
    use super::*;
    use std::os::unix::fs::DirBuilderExt;
    use tokio::net::{UnixListener, UnixStream};
    pub(crate) fn new_home(home: &Path) -> Result<()> {
        std::fs::DirBuilder::new().mode(0o700).create(home)?;
        Ok(())
    }
    pub(super) async fn connect(home: &Path) -> Result<UnixStream> {
        Ok(UnixStream::connect(home.join("control")).await?)
    }
    pub(crate) async fn listen(home: &Path, ep: Endpoint, state: Shared) -> Result<()> {
        let path = home.join("control");
        if path.exists() {
            std::fs::remove_file(&path)?
        }
        let listener = UnixListener::bind(path)?;
        loop {
            handle(listener.accept().await?.0, ep.clone(), state.clone());
        }
    }
}
pub(crate) use platform::{listen, new_home};
async fn receive(io: &mut (impl AsyncRead + Unpin), max: usize) -> Result<Vec<u8>> {
    let len = io.read_u32().await? as usize;
    ensure!(len <= max);
    let mut data = vec![0; len];
    io.read_exact(&mut data).await?;
    Ok(data)
}
async fn send(io: &mut (impl AsyncWrite + Unpin), data: &[u8]) -> Result<()> {
    io.write_u32(data.len().try_into()?).await?;
    io.write_all(data).await?;
    Ok(())
}
/// Screens `kinlink.exe --open` may ask for. The window maps each name to a page and does nothing else.
pub const SCREENS: [&str; 12] = [
    "home", "friends", "decisions", "majlis", "projects", "workers", "shelf", "workspace", "settings",
    "circle", "pairing", "feedback",
];
/// The allowlisted name, as our own constant: text from another process never reaches the window.
pub fn screen(name: &str) -> Option<&'static str> {
    SCREENS.into_iter().find(|s| *s == name)
}
/// Names the one-window lock of a profile. Not secret: any program of this user can compute it.
pub fn window_key(home: &Path) -> String {
    let full = std::path::absolute(home).unwrap_or_else(|_| home.into());
    blake3::hash(full.to_string_lossy().to_lowercase().as_bytes()).to_hex()[..32].to_owned()
}
type Opener = Box<dyn Fn(&'static str) + Send + Sync>;
static OPENER: std::sync::OnceLock<Opener> = std::sync::OnceLock::new();
/// The desktop window registers here. A daemon without a window never does.
pub fn on_open(f: Opener) {
    let _ = OPENER.set(f);
}
fn open(state: &Shared, name: &str) -> Result<Value, String> {
    let name = screen(name).ok_or("window only")?;
    let show = OPENER.get().ok_or("no window")?;
    // Coming to the front takes the owner's focus, so another program cannot do it endlessly.
    if !state.lock().unwrap().charge("open".into(), 24) {
        return Err("slow down".into());
    }
    show(name);
    Ok(json!(true))
}
/// Second `--open` process: asks the running window for one screen. False when there is no window to ask.
#[cfg(windows)]
pub async fn hand_over(home: &Path, name: &'static str) -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::{
        System::Pipes::GetNamedPipeServerProcessId, UI::WindowsAndMessaging::AllowSetForegroundWindow,
    };
    const ERROR_PIPE_BUSY: i32 = 231;
    let mut tries = 0;
    let mut io = loop {
        match platform::connect(home).await {
            Ok(io) => break io,
            Err(e) => {
                let busy = e
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|e| e.raw_os_error() == Some(ERROR_PIPE_BUSY));
                if !busy || tries == 40 {
                    return false;
                }
                tries += 1;
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    };
    // Windows lets the process the owner just started pass on its right to come to the front.
    let mut pid = 0;
    // SAFETY: the handle is open for the whole call and pid is a valid out pointer.
    unsafe {
        if GetNamedPipeServerProcessId(io.as_raw_handle(), &mut pid) != 0 {
            AllowSetForegroundWindow(pid);
        }
    }
    let reply = timeout(Duration::from_secs(5), async {
        send(&mut io, &serde_json::to_vec(&["open", name])?).await?;
        let reply: Result<Value, String> = outside::json(&receive(&mut io, 4096).await?)?;
        io.write_u8(1).await?;
        Ok::<_, anyhow::Error>(reply)
    })
    .await;
    // Only a daemon that says it has no window lets this process open one. A busy window counts as running.
    !matches!(reply, Ok(Ok(Err(e))) if e == "no window")
}
fn handle(
    mut io: impl AsyncRead + AsyncWrite + Unpin + Send + 'static,
    ep: Endpoint,
    state: Shared,
) {
    tokio::spawn(timeout(Duration::from_secs(25), async move {
        let args: Vec<String> = outside::json(&receive(&mut io, 65536).await?)?;
        let ep = state
            .lock()
            .unwrap()
            .endpoints
            .as_ref()
            .map(|t| t.borrow().clone())
            .unwrap_or(ep);
        let result = if args.first().is_some_and(|a| a == "open") {
            match args.as_slice() {
                [_, name] => open(&state, name),
                _ => Err("window only".to_owned()),
            }
        } else if state.lock().unwrap().dev_owner
            || args == ["tile"]
            || matches!(
                args.first().map(String::as_str),
                Some("status" | "mcp-request")
            ) {
            command(&ep, &state, args).await.map_err(|e| e.to_string())
        } else if args == ["preview"] {
            Ok(json!({"count":state.lock().unwrap().inbox.preview().as_array().map_or(0,Vec::len)}))
        } else {
            Err("window only".to_owned())
        };
        send(&mut io, &serde_json::to_vec(&result)?).await?;
        io.read_u8().await?;
        Ok::<_, anyhow::Error>(())
    }));
}
pub async fn call(home: &Path, args: Vec<String>) -> Result<Value> {
    let mut io = platform::connect(home).await?;
    send(&mut io, &serde_json::to_vec(&args)?).await?;
    let reply: Result<Value, String> =
        outside::json(&receive(&mut io, 16 * 1024 * 1024).await?)?;
    io.write_u8(1).await?;
    reply.map_err(|e| anyhow!(e))
}
