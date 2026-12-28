// SPDX-License-Identifier: GPL-3.0-only

use super::prepare_list;
use adblock::{Engine, request::Request};
use std::fmt::Write;
use std::hint::black_box;
use std::time::Instant;

const HOSTS: usize = 10_000;
const ROUNDS: usize = 16;

fn fixture() -> String {
    let mut text = String::from("[Adblock Plus 2.0]\n! Offline benchmark\n");
    for i in 0..HOSTS {
        writeln!(text, "||ads{i}.example^$script,image,third-party").unwrap();
        writeln!(text, "@@||ads{i}.example/allowed.js$script").unwrap();
        writeln!(text, "news{i}.example##.sponsor-{i}").unwrap();
        if i % 10 == 0 {
            writeln!(text, "news{i}.example##+js(noop)").unwrap();
            writeln!(text, "||ads{i}.example^$to=news.example").unwrap();
        }
    }
    text
}

fn requests() -> Vec<(Request, bool)> {
    let mut cases = Vec::new();
    for i in 0..1024 {
        let host = format!("ads{}.example", (i * 7919) % HOSTS);
        for (target, path, kind, third_party, blocked) in [
            (&*host, "ad.js", "script", true, true),
            (&*host, "banner.gif", "image", true, true),
            (&*host, "allowed.js", "script", true, false),
            (&*host, "style.css", "stylesheet", true, false),
            (&*host, "ad.js", "script", false, false),
            ("cdn.example", "banner.gif", "image", true, false),
        ] {
            let source = if third_party { "news.example" } else { target };
            let request = Request::new_preparsed(
                &format!("https://{target}/{path}"),
                target,
                source,
                kind,
                third_party,
                "GET",
            );
            cases.push((request, blocked));
        }
    }
    cases
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn peak_rss_bytes() -> u64 {
    let mut usage = std::mem::MaybeUninit::uninit();
    assert_eq!(
        unsafe { libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) },
        0
    );
    let rss = unsafe { usage.assume_init() }.ru_maxrss as u64;
    if cfg!(target_os = "macos") {
        rss
    } else {
        rss * 1024
    }
}

#[test]
#[ignore = "offline performance measurement; see docs/shields-syntax.md"]
fn matcher() {
    let input = fixture();
    let start = Instant::now();
    let prepared = prepare_list(&input).unwrap();
    let audit = start.elapsed();
    let accepted = prepared.rules.lines().count();
    assert_eq!((accepted, prepared.skipped), (30_000, 2_000));
    let start = Instant::now();
    let engine = Engine::new_with_list_text(prepared.rules);
    let build = start.elapsed();
    let cases = requests();
    for (request, expected) in &cases {
        assert_eq!(
            engine.check_network_request(request).should_block(),
            *expected
        );
    }
    let mut samples = Vec::with_capacity(ROUNDS * cases.len());
    let mut blocked = 0;
    for _ in 0..ROUNDS {
        for (request, expected) in &cases {
            let start = Instant::now();
            let result = black_box(engine.check_network_request(black_box(request)));
            samples.push(start.elapsed().as_nanos());
            assert_eq!(result.should_block(), *expected);
            blocked += usize::from(result.should_block());
        }
    }
    samples.sort_unstable();
    let percentile = |p| samples[(samples.len() - 1) * p / 100];
    println!(
        "{} bytes, {accepted} accepted, {} skipped; audit {audit:?}, engine build {build:?}",
        input.len(),
        prepared.skipped,
    );
    println!(
        "{} decisions, {blocked} blocked, {} allowed; p50/p95/p99: {}/{}/{} ns",
        samples.len(),
        samples.len() - blocked,
        percentile(50),
        percentile(95),
        percentile(99),
    );
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    println!("process peak RSS: {} bytes", peak_rss_bytes());
}

#[test]
#[ignore = "uses locally saved publisher snapshots; see docs/shields-syntax.md"]
fn publisher_lists() {
    let mut rules = String::new();
    for path in std::env::split_paths(&std::env::var_os("SHIELDS_LISTS").unwrap()) {
        let source = std::fs::read_to_string(path).unwrap();
        rules.push_str(&prepare_list(&source).unwrap().rules);
    }
    println!("{} rules, {} bytes", rules.lines().count(), rules.len());
    let engine = Engine::new_with_list_text(rules);
    for (host, path, kind, blocked) in [
        (
            "pagead2.googlesyndication.com",
            "pagead/js/adsbygoogle.js",
            "script",
            true,
        ),
        ("www.google-analytics.com", "analytics.js", "script", true),
        ("connect.facebook.net", "en_US/fbevents.js", "script", true),
        (
            "securepubads.g.doubleclick.net",
            "tag/js/gpt.js",
            "script",
            true,
        ),
        ("static.example.org", "app.js", "script", false),
        ("images.example.org", "hero.jpg", "image", false),
        ("news.example", "site.css", "stylesheet", false),
        ("fonts.example.org", "type.woff2", "font", false),
    ] {
        let request = Request::new_preparsed(
            &format!("https://{host}/{path}"),
            host,
            "news.example",
            kind,
            host != "news.example",
            "GET",
        );
        assert_eq!(
            engine.check_network_request(&request).should_block(),
            blocked,
            "{host}"
        );
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    println!("process peak RSS: {} bytes", peak_rss_bytes());
}
