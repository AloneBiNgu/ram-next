//! The `roblox-player:` URI the website hands to the installed client.
//!
//! Format checked against the website's `GameLaunch.js` (served 2026-10-24), as recorded in
//! https://github.com/inspectsoftware/RoALT/blob/main/docs/research/fixtures/authlaunch-web-launch-uri-spec.json:
//! PlaceLauncher now lives on `www.roblox.com/Game/PlaceLauncher.ashx` (upstream's assetgame host is legacy),
//! every request carries `joinAttemptId` + `joinAttemptOrigin`, and `channel:` is omitted on Windows.

use std::fmt::Write;

use super::Target;

pub const PLACE_LAUNCHER: &str = "https://www.roblox.com/Game/PlaceLauncher.ashx";

/// `PlaceLauncher.ashx` URL for `target`, parameters in the website's order.
pub fn place_launcher_url(target: &Target, browser_tracker_id: &str, join_attempt_id: &str) -> String {
    let (request, origin, params): (_, _, Vec<(&str, String)>) = match target {
        Target::Normal { place } => (
            "RequestGame",
            "PlayButton",
            vec![("placeId", place.to_string()), ("isPlayTogetherGame", "false".into())],
        ),
        Target::Job { place, job } => (
            "RequestGameJob",
            "JoinInstance",
            vec![
                ("placeId", place.to_string()),
                ("gameId", job.clone()),
                ("isPlayTogetherGame", "false".into()),
            ],
        ),
        Target::Private {
            place,
            access_code,
            link_code,
        } => {
            let mut v = vec![("placeId", place.to_string())];
            // The website drops empty ones: share-link joins send only `linkCode`.
            v.extend(
                access_code
                    .iter()
                    .filter(|s| !s.is_empty())
                    .map(|s| ("accessCode", s.clone())),
            );
            v.extend(
                link_code
                    .iter()
                    .filter(|s| !s.is_empty())
                    .map(|s| ("linkCode", s.clone())),
            );
            ("RequestPrivateGame", "PlayButton", v)
        }
        Target::Follow { user_id } => ("RequestFollowUser", "JoinUser", vec![("userId", user_id.to_string())]),
    };
    let mut url = format!(
        "{PLACE_LAUNCHER}?request={request}&browserTrackerId={}",
        encode(browser_tracker_id)
    );
    for (k, v) in params
        .iter()
        .map(|(k, v)| (*k, v.as_str()))
        .chain([("joinAttemptId", join_attempt_id), ("joinAttemptOrigin", origin)])
    {
        let _ = write!(url, "&{k}={}", encode(v).replace("%20", "+"));
    }
    url
}

/// The full URI; `ticket` is the one-time auth ticket, so the result must never be logged.
pub fn build_launch_uri(
    ticket: &str,
    place_launcher_url: &str,
    browser_tracker_id: &str,
    launch_time_ms: u64,
    locale: &str,
) -> String {
    let (ticket, url, btid, locale) = (
        encode(ticket),
        encode(place_launcher_url),
        encode(browser_tracker_id),
        encode(locale),
    );
    format!(
        "roblox-player:1+launchmode:play+gameinfo:{ticket}+launchtime:{launch_time_ms}+placelauncherurl:{url}+browsertrackerid:{btid}+robloxLocale:{locale}+gameLocale:{locale}+LaunchExp:InApp"
    )
}

/// JavaScript's `encodeURIComponent`.
pub(crate) fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// A random UUID v4, the website's `joinAttemptId`.
pub fn join_attempt_id() -> String {
    let mut b = crate::crypto::random::<16>();
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

#[cfg(test)]
mod tests {
    use super::*;

    const BTID: &str = "1234567890";
    const ATTEMPT: &str = "11111111-2222-4333-8444-555555555555";
    const TIME: u64 = 1_792_839_000_000;

    fn uri(t: &Target) -> String {
        build_launch_uri("<TICKET>", &place_launcher_url(t, BTID, ATTEMPT), BTID, TIME, "en_us")
    }

    // Golden strings: the website examples from the fixture cited at the top of this file.
    #[test]
    fn normal_matches_website() {
        assert_eq!(
            uri(&Target::Normal { place: 1818 }),
            "roblox-player:1+launchmode:play+gameinfo:%3CTICKET%3E+launchtime:1792839000000+placelauncherurl:https%3A%2F%2Fwww.roblox.com%2FGame%2FPlaceLauncher.ashx%3Frequest%3DRequestGame%26browserTrackerId%3D1234567890%26placeId%3D1818%26isPlayTogetherGame%3Dfalse%26joinAttemptId%3D11111111-2222-4333-8444-555555555555%26joinAttemptOrigin%3DPlayButton+browsertrackerid:1234567890+robloxLocale:en_us+gameLocale:en_us+LaunchExp:InApp"
        );
    }

    #[test]
    fn job_matches_website() {
        let t = Target::Job {
            place: 1818,
            job: "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee".into(),
        };
        assert_eq!(
            uri(&t),
            "roblox-player:1+launchmode:play+gameinfo:%3CTICKET%3E+launchtime:1792839000000+placelauncherurl:https%3A%2F%2Fwww.roblox.com%2FGame%2FPlaceLauncher.ashx%3Frequest%3DRequestGameJob%26browserTrackerId%3D1234567890%26placeId%3D1818%26gameId%3Daaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee%26isPlayTogetherGame%3Dfalse%26joinAttemptId%3D11111111-2222-4333-8444-555555555555%26joinAttemptOrigin%3DJoinInstance+browsertrackerid:1234567890+robloxLocale:en_us+gameLocale:en_us+LaunchExp:InApp"
        );
    }

    #[test]
    fn private_link_matches_website() {
        let t = Target::Private {
            place: 1818,
            access_code: None,
            link_code: Some("12345678901234567890123456789012".into()),
        };
        assert_eq!(
            uri(&t),
            "roblox-player:1+launchmode:play+gameinfo:%3CTICKET%3E+launchtime:1792839000000+placelauncherurl:https%3A%2F%2Fwww.roblox.com%2FGame%2FPlaceLauncher.ashx%3Frequest%3DRequestPrivateGame%26browserTrackerId%3D1234567890%26placeId%3D1818%26linkCode%3D12345678901234567890123456789012%26joinAttemptId%3D11111111-2222-4333-8444-555555555555%26joinAttemptOrigin%3DPlayButton+browsertrackerid:1234567890+robloxLocale:en_us+gameLocale:en_us+LaunchExp:InApp"
        );
    }

    #[test]
    fn follow_matches_website() {
        assert_eq!(
            uri(&Target::Follow { user_id: 1 }),
            "roblox-player:1+launchmode:play+gameinfo:%3CTICKET%3E+launchtime:1792839000000+placelauncherurl:https%3A%2F%2Fwww.roblox.com%2FGame%2FPlaceLauncher.ashx%3Frequest%3DRequestFollowUser%26browserTrackerId%3D1234567890%26userId%3D1%26joinAttemptId%3D11111111-2222-4333-8444-555555555555%26joinAttemptOrigin%3DJoinUser+browsertrackerid:1234567890+robloxLocale:en_us+gameLocale:en_us+LaunchExp:InApp"
        );
    }

    #[test]
    fn access_code_precedes_link_code_and_ticket_is_encoded() {
        let t = Target::Private {
            place: 1,
            access_code: Some("x y".into()),
            link_code: Some("2".into()),
        };
        assert!(place_launcher_url(&t, BTID, ATTEMPT).contains("&placeId=1&accessCode=x+y&linkCode=2&joinAttemptId="));
        let u = build_launch_uri("a+b c", "u", BTID, 0, "vi_vn");
        assert_eq!(
            u,
            "roblox-player:1+launchmode:play+gameinfo:a%2Bb%20c+launchtime:0+placelauncherurl:u+browsertrackerid:1234567890+robloxLocale:vi_vn+gameLocale:vi_vn+LaunchExp:InApp"
        );
    }
}
