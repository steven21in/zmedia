use crate::http::*;
use crate::fake::{Call, Fake};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{RootCertStore, ServerConfig, ServerConnection};
use std::io::{Read, Write};
use std::sync::Arc;

/// Get all of `url`: what came, and the getter.
fn all(f: &mut Fake, tls: &Tls, url: &str) -> Result<(Vec<u8>, Get), String> {
    let mut g = Get::new(f, tls, url)?;
    let mut to = vec![];
    while !g.done {
        g.step(f, &mut to, 7)?;
        f.now += 10;
    }
    Ok((to, g))
}

fn says(f: &mut Fake, at: &str, answer: &'static str) {
    let s = move |c: &mut Call, _: &[u8]| {
        if c.note == 0 && c.heard.ends_with(b"\r\n\r\n") {
            c.note = 1;
            c.say = answer.into();
            c.ended = true;
        }
    };
    f.servers.insert(at.into(), Box::new(s));
}

#[test]
fn addresses() {
    let u = Url::parse(" HTTPS://User:pw@Radio.Example:8443/a/b?c=d#e ").unwrap();
    assert_eq!((u.tls, u.host.as_str(), u.port, u.path.as_str()), (true, "radio.example", 8443, "/a/b?c=d"));
    assert_eq!(Url::parse("http://a.b?x").unwrap().path, "/?x");
    for t in ["", "a.b/c", "ftp://a.b", "http://", "http://a b/", "http://a/b\r\nX: y", "http://a:x/"] {
        assert_eq!(Url::parse(t), None, "{t}");
    }
    let to = |t: &str| u.follow(t).map(|u| format!("{} {} {} {}", u.tls, u.host, u.port, u.path)).unwrap();
    assert_eq!(to("http://c.d/"), "false c.d 80 /");
    assert_eq!(to("//c.d/x"), "true c.d 443 /x");
    assert_eq!(to("/x"), "true radio.example 8443 /x");
    assert_eq!(to("x"), "true radio.example 8443 /a/x");
    assert_eq!(quoted("Rock & Pöp"), "Rock%20%26%20P%C3%B6p");
}

#[test]
fn answers_of_every_kind() {
    let mut f = Fake::new(1, 1);
    let tls = Tls::new();
    says(&mut f, "a.b:80", "HTTP/1.1 302 Found\r\nLocation: http://c.d:81/x\r\n\r\n");
    says(&mut f, "c.d:81", "HTTP/1.1 200 OK\r\nContent-Type: Text/Plain; charset=x\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nabcd\r\n10;x=y\r\n0123456789abcdef\r\n0\r\n\r\n");
    let (d, g) = all(&mut f, &tls, "http://a.b/").unwrap();
    assert_eq!((d.as_slice(), g.kind.as_str()), (&b"abcd0123456789abcdef"[..], "text/plain"));
    assert!(f.calls.iter().all(|c| c.closed));
    assert!(f.calls[1].heard.starts_with(b"GET /x HTTP/1.1\r\nHost: c.d:81\r\n"));
    says(&mut f, "e.f:80", "HTTP/1.0 200 OK\r\nContent-Length: 3\r\n\r\nabcdef");
    assert_eq!(all(&mut f, &tls, "http://e.f/").unwrap().0, b"abc");
    says(&mut f, "e.f:80", "ICY 200 OK\r\nicy-name: Tide FM\r\n\r\nall of it");
    let (d, g) = all(&mut f, &tls, "http://e.f/").unwrap();
    assert_eq!((d.as_slice(), g.name.as_str()), (&b"all of it"[..], "Tide FM"));
    says(&mut f, "a.b:80", "HTTP/1.1 302 Found\r\nLocation: /\r\n\r\n");
    for (at, answer) in [("a.b:80", ""), ("e.f:80", "HTTP/1.1 404 No\r\n\r\n"), ("e.f:80", "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nabc"), ("e.f:80", "nonsense\r\n\r\n")] {
        if !answer.is_empty() {
            says(&mut f, at, answer);
        }
        assert!(all(&mut f, &tls, &format!("http://{}/", at.split(':').next().unwrap())).is_err(), "{answer}");
    }
    assert!(all(&mut f, &tls, "http://nobody.there/").is_err());
    // One that says nothing.
    f.servers.insert("g.h:80".into(), Box::new(|_, _| ()));
    assert_eq!(all(&mut f, &tls, "http://g.h/").err().unwrap(), "The server doesn't answer.");
}

#[test]
fn titles_come_out_of_the_sound() {
    let mut f = Fake::new(1, 1);
    let mut g = Get::new(&mut f, &Tls::new(), "http://a.b/").unwrap();
    (g.every, g.until) = (5, 5);
    let mut b = b"abcde\0fghij\x03StreamTitle='It's Late - Ada Brook';".to_vec();
    b.resize(12 + 48, 0);
    b.extend(b"klm");
    let (mut sound, mut from) = (vec![], vec![]);
    for c in b {
        from.push(c);
        g.untitle(&mut from, &mut sound);
    }
    assert_eq!((sound.as_slice(), g.title.as_deref()), (&b"abcdefghijklm"[..], Some("It's Late - Ada Brook")));
}

/// A server with a certificate by an authority of its own, both made by `openssl` now.
/// None: there is no openssl.
fn safe_server(f: &mut Fake) -> Option<RootCertStore> {
    let dir = std::env::temp_dir().join(format!("lz-radio-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let make = "openssl req -x509 -newkey rsa:2048 -nodes -keyout ca.key -subj '/CN=Test authority' -days 30 -out ca.pem && \
        openssl req -new -newkey rsa:2048 -nodes -keyout key.pem -subj '/CN=radio.test' -out r.csr && \
        printf 'subjectAltName=DNS:radio.test\\nbasicConstraints=CA:FALSE\\n' > e && \
        openssl x509 -req -in r.csr -CA ca.pem -CAkey ca.key -CAcreateserial -days 20 -extfile e -out cert.pem && \
        openssl x509 -in ca.pem -outform der -out ca.der && openssl x509 -in cert.pem -outform der -out cert.der && \
        openssl pkcs8 -topk8 -nocrypt -in key.pem -outform der -out key.der";
    let ok = std::process::Command::new("sh").args(["-c", make]).current_dir(&dir).output().is_ok_and(|o| o.status.success());
    let read = |n: &str| std::fs::read(dir.join(n)).unwrap();
    let made = ok.then(|| (read("ca.der"), read("cert.der"), read("key.der")));
    let _ = std::fs::remove_dir_all(&dir);
    let (ca, cert, key) = made?;
    let mut roots = RootCertStore::empty();
    roots.add(CertificateDer::from(ca)).unwrap();
    let c = ServerConfig::builder_with_provider(Arc::new(rustls_rustcrypto::provider())).with_safe_default_protocol_versions().unwrap().with_no_client_auth();
    let c = Arc::new(c.with_single_cert(vec![CertificateDer::from(cert)], PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key))).unwrap());
    let mut talks: Vec<(usize, ServerConnection)> = vec![];
    let serve = move |call: &mut Call, mut d: &[u8]| {
        if call.note == 0 {
            talks.push((talks.len() + 1, ServerConnection::new(c.clone()).unwrap()));
            call.note = talks.len();
        }
        let s = &mut talks[call.note - 1].1;
        while !d.is_empty() {
            s.read_tls(&mut d).unwrap();
            if s.process_new_packets().is_err() {
                call.ended = true;
                return;
            }
        }
        let mut b = [0u8; 4096];
        if s.reader().read(&mut b).is_ok_and(|n| b[..n].ends_with(b"\r\n\r\n")) {
            s.writer().write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\n\r\nsafe sound.").unwrap();
        }
        while s.wants_write() {
            s.write_tls(&mut call.say).unwrap();
        }
    };
    f.servers.insert("radio.test:443".into(), Box::new(serve));
    Some(roots)
}

#[test]
fn a_safe_connection() {
    let mut f = Fake::new(1, 1);
    let Some(roots) = safe_server(&mut f) else {
        return eprintln!("no openssl: not tested");
    };
    f.servers.insert("other.test:443".into(), Box::new(|_, _| ()));
    f.time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let ours = Tls::trusting(roots);
    assert_eq!(all(&mut f, &ours, "https://radio.test/").unwrap().0, b"safe sound.");
    assert!(!f.calls[0].heard.windows(3).any(|w| w == b"GET"));
    // By an authority nobody knows; out of date.
    let no = "The server can't prove who it is, so it wasn't connected.";
    assert_eq!(all(&mut f, &Tls::new(), "https://radio.test/").err().unwrap(), no);
    f.time += 40 * 86400;
    assert_eq!(all(&mut f, &ours, "https://radio.test/").err().unwrap(), no);
    // The clock isn't set.
    f.time = 0;
    assert!(all(&mut f, &ours, "https://radio.test/").is_err());
}

#[test]
fn a_part_is_the_part_asked_for() {
    let mut f = Fake::new(1, 1);
    let tls = Tls::new();
    let mut get = |answer: &'static str| {
        says(&mut f, "a.b:80", answer);
        let mut g = Get::part(&mut f, &tls, "http://a.b/", Some((5, 3)))?;
        let mut to = vec![];
        while !g.done {
            g.step(&mut f, &mut to, 7)?;
            f.now += 10;
        }
        assert!(String::from_utf8_lossy(&f.calls.last().unwrap().heard).contains("\r\nRange: bytes=5-7\r\n"));
        Ok::<_, String>(to)
    };
    assert_eq!(get("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 5-7/20\r\nContent-Length: 3\r\n\r\nfgh").unwrap(), b"fgh");
    for other in ["206 Partial Content\r\nContent-Range: bytes 0-2/20", "206 Partial Content", "200 OK"] {
        assert!(get(Box::leak(format!("HTTP/1.1 {other}\r\nContent-Length: 3\r\n\r\nabc").into_boxed_str())).is_err(), "{other}");
    }
}
