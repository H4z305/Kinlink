use std::{
    env,
    fs::OpenOptions,
    io::{Read, Write},
};
fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let mut body = String::new();
    std::io::stdin().read_to_string(&mut body).unwrap();
    let root = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .to_owned();
    writeln!(
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(root.join("calls"))
            .unwrap(),
        "{}\t{}",
        args.join(" "),
        body
    )
    .unwrap();
    let sha = if root.join("moved").exists() {
        "b"
    } else {
        "a"
    }
    .repeat(40);
    match &args[..] {
        [op, ..] if op == "auth" => {
            assert_eq!(args, ["auth", "status", "--hostname", "github.com"])
        }
        [_, path] if path == "user" => print!(r#"{{"login":"fixture"}}"#),
        [_, path] if path.contains("/git/ref/heads/") => {
            let branch = path.split("/git/ref/heads/").nth(1).unwrap();
            print!(r#"{{"ref":"refs/heads/{branch}","object":{{"type":"commit","sha":"{sha}"}}}}"#)
        }
        [_, path] if path.contains("/git/commits/") => print!(r#"{{"tree":{{"sha":"{sha}"}}}}"#),
        [_, path] if path.contains("/git/trees/") => print!(
            r#"{{"truncated":false,"tree":[{{"path":"AGENTS.md","size":5,"mode":"100644","type":"blob","sha":"{sha}"}}]}}"#
        ),
        [_, path] if path.contains("/git/blobs/") => {
            print!(r#"{{"encoding":"base64","content":"aGVsbG8="}}"#)
        }
        [_, path] if path.contains("/compare/") => print!(
            r#"{{"files":[{{"filename":"README.md","status":"added","additions":2,"deletions":0}}]}}"#
        ),
        [_, _, method, ..] if method == "--method" => print!("{{}}"),
        _ => panic!("unexpected request"),
    }
}
