//! The command line of the IDE (`docs/cli.md`, section 8), without opening a window.

use std::process::Command;

fn run(args: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_labcraft")).args(args).output().unwrap();
    (output.status.code(), String::from_utf8_lossy(&output.stdout).into_owned(), String::from_utf8_lossy(&output.stderr).into_owned())
}

#[test]
fn help_and_version_print_and_exit_with_0() {
    let (code, out, _) = run(&["--help"]);
    assert_eq!(code, Some(0));
    assert!(out.starts_with("usage: labcraft [--lib-path DIR]... [--theme light|dark] [--style FILE] [FOLDER | FILE]"), "{out}");
    let (code, out, _) = run(&["--version"]);
    assert_eq!((code, out.trim()), (Some(0), concat!("labcraft ", env!("CARGO_PKG_VERSION"))));
}

#[test]
fn wrong_usage_exits_with_2_and_says_why() {
    let notes = std::env::temp_dir().join(format!("labcraft-notes-{}.txt", std::process::id()));
    std::fs::write(&notes, "notes\n").unwrap();
    let not_a_program = format!("`{}` is neither a folder nor a .lcf, a .lct or a labcraft.toml file", notes.display());
    for (args, said) in [
        (&["a", "b"][..], "one folder or file at most"),
        (&["--theme", "blue"][..], "--theme takes light or dark"),
        (&["--watch"][..], "unknown option `--watch`"),
        (&[notes.to_str().unwrap()][..], not_a_program.as_str()),
    ] {
        let (code, out, err) = run(args);
        assert_eq!(code, Some(2), "{args:?}");
        assert!(out.is_empty());
        assert!(err.starts_with(&format!("labcraft: {said}\nusage: labcraft")), "{err}");
    }
    let _ = std::fs::remove_file(&notes);
}

/// A library of the keyboard that does not load (#1124): the window does not start, the message names the library, and
/// the exit code is 1; 101 is for a bug. A file that is no library stands before the one of the system, and the display
/// does not exist, so no window opens.
#[cfg(target_os = "linux")]
#[test]
fn a_library_that_the_window_lacks_is_named() {
    let scratch = std::env::temp_dir().join(format!("labcraft-no-library-{}", std::process::id()));
    for (display, library) in [("DISPLAY", "libxkbcommon-x11.so"), ("WAYLAND_DISPLAY", "libxkbcommon.so")] {
        let folder = scratch.join(library);
        std::fs::create_dir_all(&folder).unwrap();
        for name in [library.to_owned(), format!("{library}.0")] {
            std::fs::write(folder.join(name), "no library\n").unwrap();
        }
        let mut command = Command::new(env!("CARGO_BIN_EXE_labcraft"));
        for unset in ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"] {
            command.env_remove(unset);
        }
        let output = command.env(display, "none").env("LD_LIBRARY_PATH", &folder).output().unwrap();
        let err = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{err}");
        assert!(err.starts_with(&format!("labcraft: the window needs the library `{library}.0`, which does not load")), "{err}");
    }
    let _ = std::fs::remove_dir_all(&scratch);
}

/// `labcraft FILE` for a project that a window shows (cli.md 8): the file goes to that window, from the root of the
/// project, and the process ends with 0, opening no window of its own. The window is played by the test: the file of
/// its channel, and its side of the proofs.
#[test]
fn a_file_of_a_project_that_a_window_shows_goes_to_that_window() {
    use labcraft_cli::attach;
    let scratch = std::env::temp_dir().join(format!("labcraft-command-line-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(scratch.join("project/.labcraft")).unwrap();
    std::fs::create_dir_all(scratch.join("project/power")).unwrap();
    std::fs::create_dir_all(scratch.join("channel")).unwrap();
    let file = scratch.join("project/power/check_power.lcf");
    std::fs::write(&file, "labcraft 1\n\nfn check_power() -> () {}\n").unwrap();
    let root = std::fs::canonicalize(scratch.join("project")).unwrap();
    let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
    let published = attach::publish(&scratch.join("channel"), &root, listener.local_addr().unwrap().port()).unwrap();
    let token = published.token().to_owned();
    let window = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut asked = None;
        attach::greet(&stream, &token, |hello| {
            asked = hello.show.clone();
            Ok(())
        })
        .unwrap();
        asked
    });
    // A window that opens all the same asks GitHub for nothing: no test touches the network (ide.md 2).
    let mut child = Command::new(env!("CARGO_BIN_EXE_labcraft"))
        .env(attach::FOLDER_VARIABLE, scratch.join("channel"))
        .env(labcraft::updates::OFF_VARIABLE, "1")
        .arg(&file)
        .spawn()
        .unwrap();
    // Not handed over, it would open a window: the test gives up after 30 s rather than wait for it.
    let mut status = None;
    for _ in 0..600 {
        status = child.try_wait().unwrap();
        if status.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let Some(status) = status else {
        let _ = child.kill();
        panic!("labcraft did not hand the file to the window");
    };
    assert_eq!(status.code(), Some(0));
    assert_eq!(window.join().unwrap().as_deref(), Some("power/check_power.lcf"));
    drop(published);
    let _ = std::fs::remove_dir_all(&scratch);
}

/// Files of one project opened together while its window is opening (cli.md 8): the processes wait for it, and each hands
/// it its file, one after the other. The window is played by the test: the lock it holds while it opens, then its channel.
#[test]
fn files_opened_together_go_to_the_window_that_is_opening() {
    use labcraft_cli::attach;
    let scratch = std::env::temp_dir().join(format!("labcraft-opened-together-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(scratch.join("project/.labcraft")).unwrap();
    std::fs::create_dir_all(scratch.join("channel")).unwrap();
    let names = ["one.lcf", "three.lcf", "two.lcf"];
    for name in names {
        let function = name.trim_end_matches(".lcf");
        std::fs::write(scratch.join("project").join(name), format!("labcraft 1\n\nfn {function}() -> () {{}}\n")).unwrap();
    }
    let root = std::fs::canonicalize(scratch.join("project")).unwrap();
    let lock = std::fs::File::create(attach::file_of(&scratch.join("channel"), &root).with_extension("lock")).unwrap();
    lock.try_lock().unwrap();
    let mut processes = names.map(|name| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_labcraft"));
        // No display: one that does not wait ends with 1 on Linux, rather than open a window.
        for unset in ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"] {
            command.env_remove(unset);
        }
        command.env(attach::FOLDER_VARIABLE, scratch.join("channel")).env(labcraft::updates::OFF_VARIABLE, "1");
        command.arg(scratch.join("project").join(name)).spawn().unwrap()
    });
    std::thread::sleep(std::time::Duration::from_millis(500));
    let early = processes.each_mut().map(|process| process.try_wait().unwrap().map(|status| status.code()));

    let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
    let published = attach::publish(&scratch.join("channel"), &root, listener.local_addr().unwrap().port()).unwrap();
    let token = published.token().to_owned();
    let (shown, asked) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut file = None;
            let greeted = attach::greet(&stream.unwrap(), &token, |hello| {
                file.clone_from(&hello.show);
                Ok(())
            });
            if greeted.is_ok() && shown.send(file).is_err() {
                return;
            }
        }
    });
    drop(lock);
    let mut codes = [None; 3];
    for _ in 0..400 {
        codes = processes.each_mut().map(|process| process.try_wait().unwrap().map(|status| status.code()));
        if codes.iter().all(Option::is_some) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    for process in &mut processes {
        let _ = process.kill();
        let _ = process.wait();
    }
    assert_eq!(early, [None; 3], "each waits for the window");
    assert_eq!(codes, [Some(Some(0)); 3], "none opens a window of its own");
    let mut files: Vec<_> = asked.try_iter().flatten().collect();
    files.sort();
    assert_eq!(files, names);
    drop(published);
    let _ = std::fs::remove_dir_all(&scratch);
}
