import re
import sys

root, side = sys.argv[1:3]
pty = f"{root}/crates/terminal/pty/src/lib.rs"
record = f"{root}/crates/tools/record/src/lib.rs"
relay = f"{root}/crates/tools/record/src/relay.rs"
main = f"{root}/crates/app/dartel/src/main.rs"


def edit(path, pairs):
    text = open(path).read()
    for old, new in pairs:
        assert text.count(old) == 1, (path, old, text.count(old))
        text = text.replace(old, new)
    open(path, "w").write(text)


mark = '''
pub fn mark(name: &str) {
    let Some(path) = env::var_os("DARTEL_MARKS") else {
        return;
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos());
    if let Ok(file) = OpenOptions::new().append(true).open(path) {
        let _ = std::io::Write::write_all(&mut &file, format!("{name} {now}\\n").as_bytes());
    }
}

#[must_use]
pub fn start_directory('''
edit(pty, [("\n#[must_use]\npub fn start_directory(", mark)])
edit(main, [("fn main() -> ExitCode {\n", 'fn main() -> ExitCode {\n    dartel_pty::mark("main");\n')])
if side == "old":
    edit(pty, [
        ("            command.pre_exec(|| {\n", '            command.pre_exec(|| {\n                mark("forked");\n'),
        ("                ioctl_tiocsctty(stdin())?;\n", '                ioctl_tiocsctty(stdin())?;\n                mark("exec");\n'),
        ("        unsafe {\n            command.pre_exec", '        mark("opened");\n        unsafe {\n            command.pre_exec'),
    ])
    edit(record, [
        ("    let tty = open().map_err(Error::Terminal)?;\n", '    dartel_pty::mark("record");\n    let tty = open().map_err(Error::Terminal)?;\n'),
        ("    let pty = Pty::spawn(command, size)", '    dartel_pty::mark("spawn");\n    let pty = Pty::spawn(command, size)'),
        ("    let start = Instant::now();\n    relay(", '    dartel_pty::mark("relay");\n    let start = Instant::now();\n    relay('),
    ])
else:
    edit(pty, [
        ("        let Ok(waiting) = open().and_then(|(master, slave)| self.raise(master, slave)) else {", '        mark("prepare");\n        let Ok(waiting) = open().and_then(|(master, slave)| {\n            mark("opened");\n            self.raise(master, slave)\n        }) else {'),
        ("        let other = self.waiting().replace(waiting);\n", '        mark("raised");\n        let other = self.waiting().replace(waiting);\n'),
        ("    let Ok(mut link) = fcntl_dupfd_cloexec", '    mark("helper");\n    let Ok(mut link) = fcntl_dupfd_cloexec'),
        ("    let entered = enter();\n", '    let entered = enter();\n    mark("entered");\n'),
        ("    let Some((report, mut command)) = asked(&request) else {", '    mark("asked");\n    let Some((report, mut command)) = asked(&request) else {'),
        ("        Ok(()) => become_program(&mut command),", '        Ok(()) => {\n            mark("exec");\n            become_program(&mut command)\n        }'),
    ])
    edit(record, [
        ("    starter.prepare();\n", '    dartel_pty::mark("record");\n    starter.prepare();\n'),
        ("    let mut keys = raw.keys(TICK)?;\n", '    dartel_pty::mark("relay");\n    let mut keys = raw.keys(TICK)?;\n'),
    ])
text = open(record).read()
if side != "old":
    found = re.findall(r"    let pty = Pty::spawn\(", text)
    assert len(found) == 1, found
    text = text.replace("    let pty = Pty::spawn(", '    dartel_pty::mark("spawn");\n    let pty = Pty::spawn(')
open(record, "w").write(text)
edit(relay, [("        display.write_all(&buffer[..count])?;\n", '        dartel_pty::mark("output");\n        display.write_all(&buffer[..count])?;\n')])
