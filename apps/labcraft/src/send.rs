//! `Send` of the form `Report a bug` (ide.md 2, "A report"): the report goes over HTTPS to the relay of the project
//! (`relay/`), on a thread of its own, once for each click of the user. It carries the text that the form shows, the
//! picture when it is ticked, and nothing else. `LABCRAFT_NO_SEND` (cli.md 8) stops it.

use std::io::{Read, Write};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use egui::ColorImage;
use labcraft_ide::report::{NotSent, Sending, Sends};

use crate::updates::{USER_AGENT, stops_every_request};

/// The relay, which a released version calls for as long as it is used: this address does not change.
const RELAY: &str = "https://labcraft-reports.corail-labs.workers.dev/v1/report";
/// The variable that stops `Send`, for a computer under a policy.
pub const OFF_VARIABLE: &str = "LABCRAFT_NO_SEND";
/// The largest picture that the relay takes, as a PNG (`relay/worker.mjs`, `MAX_BODY`).
const MAX_PICTURE: usize = 2 << 20;
/// What the relay takes: a line of JSON with the text, then the picture in base64.
const TYPE: &str = "application/vnd.labcraft.report";
/// How long a report has to leave and to be answered: a picture on a slow line, then the two or three writes of the relay.
const PATIENCE: Duration = Duration::from_secs(90);
const PATIENCE_TO_CONNECT: Duration = Duration::from_secs(15);

/// Sends a body to the relay (blocking: it runs on the thread of the sending): the status of its answer. Tests give their own.
pub type Post = Arc<dyn Fn(&str) -> Result<u16, NotSent> + Send + Sync>;

/// The sending of the app.
pub struct Sender {
    post: Post,
    off: bool,
    waiting: Option<Receiver<Result<(), NotSent>>>,
}

impl Sender {
    /// To the relay, unless the variable says no.
    pub fn of_the_process() -> Sender {
        Sender::new(Arc::new(|body| post(RELAY, body, PATIENCE)), stops_every_request(std::env::var_os(OFF_VARIABLE)))
    }

    pub fn new(post: Post, off: bool) -> Sender {
        Sender { post, off, waiting: None }
    }

    /// What the form says of `Send`.
    pub fn sends(&self) -> Sends {
        if self.off { Sends::Off } else { Sends::Yes }
    }

    /// Sends a report; nothing while another is on its way, nor on a computer that does not send. `wake` is called when it ends,
    /// so that the window says so.
    pub fn send(&mut self, report: Sending, wake: impl Fn() + Send + 'static) {
        if self.off || self.waiting.is_some() {
            return;
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        let post = Arc::clone(&self.post);
        // A thread that does not start drops the channel, which `ended` tells.
        let _ = std::thread::Builder::new().name("labcraft-send".to_owned()).spawn(move || {
            let _ = sender.send(body(&report).and_then(|body| judged(post(&body)?)));
            wake();
        });
        self.waiting = Some(receiver);
    }

    /// What the report on its way came to, once.
    pub fn ended(&mut self) -> Option<Result<(), NotSent>> {
        let end = match self.waiting.as_ref()?.try_recv() {
            Ok(end) => end,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(NotSent::Unknown),
        };
        self.waiting = None;
        Some(end)
    }
}

/// What an answer of the relay says (`relay/README.md`).
fn judged(status: u16) -> Result<(), NotSent> {
    match status {
        201 => Ok(()),
        413 => Err(NotSent::TooLarge),
        429 => Err(NotSent::Busy),
        // The relay could not say, or something between it and here answered in its place.
        500 | 504.. => Err(NotSent::Unknown),
        _ => Err(NotSent::Refused),
    }
}

/// The body of the request: a line of JSON with the text, then the picture as a PNG in base64.
fn body(report: &Sending) -> Result<String, NotSent> {
    let mut body = format!("{}\n", serde_json::json!({ "text": report.text }));
    if let Some(picture) = &report.picture {
        let png = png_of(picture).map_err(|_| NotSent::TooLarge)?;
        body.push_str(&labcraft_trace::number::base64(&png));
    }
    Ok(body)
}

/// The bytes of a PNG, which stop at [`MAX_PICTURE`].
#[derive(Default)]
struct Bounded(Vec<u8>);

impl Write for Bounded {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.0.len() + bytes.len() > MAX_PICTURE {
            return Err(std::io::ErrorKind::FileTooLarge.into());
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The picture of the window, which has no transparency, written row by row: it can hold 35 million pixels.
fn png_of(picture: &ColorImage) -> Result<Vec<u8>, png::EncodingError> {
    let [width, height] = picture.size.map(|side| u32::try_from(side).unwrap_or(u32::MAX));
    let mut bytes = Bounded::default();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    let mut stream = writer.stream_writer()?;
    for row in picture.pixels.chunks(picture.size[0].max(1)) {
        let row: Vec<u8> = row.iter().flat_map(|pixel| [pixel.r(), pixel.g(), pixel.b()]).collect();
        stream.write_all(&row)?;
    }
    stream.finish()?;
    writer.finish()?;
    Ok(bytes.0)
}

/// One POST, by the proxy of the system as the checks for a newer version. Nothing is followed nor tried again: a report arrives once.
fn post(address: &str, body: &str, patience: Duration) -> Result<u16, NotSent> {
    let local = craft_update::http::is_loopback(address);
    let agent = ureq::Agent::config_builder()
        .tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .proxy(if local { None } else { craft_update::proxy::pick() })
        .https_only(!local)
        .timeout_connect(Some(PATIENCE_TO_CONNECT))
        .timeout_global(Some(patience))
        .http_status_as_error(false)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .user_agent(USER_AGENT)
        .build()
        .new_agent();
    let mut leaving = Leaving { body: body.as_bytes(), left: false };
    let request = agent.post(address).header("Content-Type", TYPE).header("Content-Length", body.len().to_string());
    let answer = request.send(ureq::SendBody::from_reader(&mut leaving));
    match answer {
        Ok(answer) => Ok(answer.status().as_u16()),
        // No network, no service, a certificate refused: whatever the reason, nothing of the report was taken to be sent.
        Err(_) if !leaving.left => Err(NotSent::NoAnswer),
        Err(_) => Err(NotSent::Unknown),
    }
}

/// A body that knows whether any of it was asked for, which comes after the connection and its TLS.
struct Leaving<'a> {
    body: &'a [u8],
    left: bool,
}

impl Read for Leaving<'_> {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        self.left = true;
        self.body.read(into)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead as _, BufReader};
    use std::net::TcpListener;
    use std::sync::Mutex;

    fn report(picture: Option<ColorImage>) -> Sending {
        Sending { text: "[Bug] A \"wire\"\n".to_owned(), picture: picture.map(Arc::new) }
    }

    /// A relay on this computer that answers one request with `answer`, or keeps it waiting: its address, and what it was sent.
    fn relay(answer: Option<&'static str>) -> (String, Receiver<(Vec<String>, String)>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/v1/report", listener.local_addr().unwrap());
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut stream = BufReader::new(listener.accept().unwrap().0);
            let mut head = Vec::new();
            loop {
                let mut line = String::new();
                stream.read_line(&mut line).unwrap();
                if line.trim().is_empty() {
                    break;
                }
                head.push(line.trim().to_ascii_lowercase());
            }
            let length = head.iter().find_map(|line| line.strip_prefix("content-length: ")).unwrap().parse().unwrap();
            let mut body = vec![0; length];
            stream.read_exact(&mut body).unwrap();
            sender.send((head, String::from_utf8(body).unwrap())).unwrap();
            match answer {
                Some(answer) => stream.get_mut().write_all(format!("HTTP/1.1 {answer}\r\nContent-Length: 0\r\n\r\n").as_bytes()).unwrap(),
                None => std::thread::sleep(Duration::from_secs(5)),
            }
        });
        (address, receiver)
    }

    /// The request holds the text and nothing of the computer: its headers are those of any request, and the name of the app without its version.
    #[test]
    fn a_report_leaves_as_it_is_and_with_nothing_else() {
        let (address, received) = relay(Some("201 Created"));
        assert_eq!(judged(post(&address, &body(&report(None)).unwrap(), PATIENCE).unwrap()), Ok(()));
        let (head, body) = received.recv().unwrap();
        assert_eq!(body, "{\"text\":\"[Bug] A \\\"wire\\\"\\n\"}\n");
        assert_eq!(head[0], "post /v1/report http/1.1");
        let mut names: Vec<&str> = head[1..].iter().map(|line| line.split(':').next().unwrap()).collect();
        names.sort_unstable();
        assert_eq!(names, ["accept", "accept-encoding", "content-length", "content-type", "host", "user-agent"]);
        assert!(head.contains(&"user-agent: labcraft".to_owned()));
    }

    #[test]
    fn each_answer_has_its_reason() {
        let cases = [
            ("413 Too Large", NotSent::TooLarge),
            ("429 Too Many", NotSent::Busy),
            ("502 Bad Gateway", NotSent::Refused),
            ("503 Unavailable", NotSent::Refused),
            ("500 Internal", NotSent::Unknown),
            ("504 Gateway Timeout", NotSent::Unknown),
            ("520 Unknown", NotSent::Unknown),
            ("200 OK", NotSent::Refused),
            ("302 Found\r\nLocation: http://127.0.0.1:1/", NotSent::Refused),
        ];
        for (answer, why) in cases {
            let (address, _received) = relay(Some(answer));
            assert_eq!(judged(post(&address, "{}", PATIENCE).unwrap()), Err(why), "{answer}");
        }
    }

    /// With no one at the address nothing left; with no answer in time, nobody knows.
    #[test]
    fn no_answer_is_not_taken_for_a_refusal() {
        let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        assert_eq!(post(&format!("http://{free}/v1/report"), "{}", PATIENCE), Err(NotSent::NoAnswer));
        // `.invalid` names no computer (RFC 2606); and a server that speaks no TLS, whose handshake fails.
        assert_eq!(post("https://labcraft.invalid/v1/report", "{}", PATIENCE), Err(NotSent::NoAnswer));
        let plain = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("https://{}/v1/report", plain.local_addr().unwrap());
        std::thread::spawn(move || plain.accept().unwrap().0.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n"));
        assert_eq!(post(&address, "{}", PATIENCE), Err(NotSent::NoAnswer));
        let (address, received) = relay(None);
        assert_eq!(post(&address, "{}", Duration::from_millis(500)), Err(NotSent::Unknown));
        assert_eq!(received.recv().unwrap().1, "{}", "CONTROL: it had left");
    }

    /// The PNG holds the pixels of the window, in their order.
    #[test]
    fn the_picture_is_that_of_the_form() {
        let mut picture = ColorImage::filled([3, 2], egui::Color32::from_rgb(1, 2, 3));
        picture.pixels[4] = egui::Color32::from_rgb(200, 100, 50);
        let body = body(&report(Some(picture))).unwrap();
        let (_, png) = body.split_once('\n').unwrap();
        let png = labcraft_trace::number::from_base64(png).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(png)).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut pixels).unwrap();
        assert_eq!((info.width, info.height, info.color_type), (3, 2, png::ColorType::Rgb));
        assert_eq!(pixels, [1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3, 200, 100, 50, 1, 2, 3]);
    }

    /// Noise does not compress: 900 x 900 pixels of 3 bytes are 2,430,000 bytes, more than 2 MiB (2,097,152); 800 x 800 are 1,920,000.
    #[test]
    fn a_picture_too_large_does_not_leave() {
        let mut seed = 1_u32;
        let mut noise = |side: usize| {
            let mut picture = ColorImage::filled([side, side], egui::Color32::BLACK);
            for pixel in &mut picture.pixels {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let [r, g, b, _] = seed.to_le_bytes();
                *pixel = egui::Color32::from_rgb(r, g, b);
            }
            body(&report(Some(picture)))
        };
        assert_eq!(noise(900), Err(NotSent::TooLarge));
        assert!(noise(800).is_ok(), "CONTROL");
    }

    /// One report at a time, off the thread of the window, whose end is said once; none on a computer that does not send.
    #[test]
    fn two_clicks_send_once() {
        let sent = Arc::new(Mutex::new(0));
        let (go, gate) = std::sync::mpsc::channel::<()>();
        let (count, gate) = (Arc::clone(&sent), Mutex::new(gate));
        let post: Post = Arc::new(move |_| {
            *count.lock().unwrap() += 1;
            let _ = gate.lock().unwrap().recv();
            Ok(201)
        });
        let mut sender = Sender::new(Arc::clone(&post), false);
        assert_eq!(sender.sends(), Sends::Yes);
        let (woken, wakes) = std::sync::mpsc::channel();
        for _ in 0..2 {
            let woken = woken.clone();
            sender.send(report(None), move || woken.send(()).unwrap());
        }
        assert_eq!(sender.ended(), None, "the window does not wait");
        go.send(()).unwrap();
        wakes.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!((sender.ended(), sender.ended()), (Some(Ok(())), None));
        assert_eq!(*sent.lock().unwrap(), 1);

        let mut off = Sender::new(post, true);
        off.send(report(None), || {});
        assert_eq!((off.sends(), off.ended(), *sent.lock().unwrap()), (Sends::Off, None, 1));
    }
}
