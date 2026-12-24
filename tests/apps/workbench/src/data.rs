use crate::models::*;
use surface::view::{Moment, Money, reader::Reader};

fn ago(seconds: i64) -> Moment {
    Moment(Reader::now().0 - seconds)
}

fn s(x: &str) -> String {
    x.into()
}

pub fn services() -> Vec<Service> {
    let one = |name: &str,
               about: &str,
               team: &str,
               live: &str,
               next: &str,
               stage,
               health,
               changed: i64,
               minor: i64,
               commits: &[(&str, &str, i64)]| Service {
        id: s(name),
        name: s(name),
        about: s(about),
        team: s(team),
        live: s(live),
        next: s(next),
        stage,
        health,
        changed: ago(changed),
        cost: Money { minor, currency: s("AUD") },
        commits: commits.iter().map(|c| Commit { what: s(c.0), who: s(c.1), at: ago(c.2) }).collect(),
    };
    use {Health::*, Stage::*};
    vec![
        one(
            "identity",
            "Sign-in, sessions and access",
            "Platform",
            "26.51.3",
            "26.52.1",
            Canary,
            Good,
            720,
            184250,
            &[("Keep a session through a key rotation", "Priya", 2400), ("Name the app on the consent page", "Tom", 7200)],
        ),
        one(
            "gateway",
            "Routes every public request",
            "Platform",
            "26.51.0",
            "26.52.0",
            Test,
            Good,
            1500,
            96120,
            &[("Refuse a request with two host headers", "Ana", 3900)],
        ),
        one(
            "catalogue",
            "Products, ranges and stock on hand",
            "Stores",
            "26.50.4",
            "26.52.2",
            Test,
            Failing,
            3900,
            41875,
            &[
                ("Read stock from the replica", "Wen", 10800),
                ("Drop the old range table", "Wen", 10800),
                ("Sort ranges by season", "Tom", 108000),
            ],
        ),
        one(
            "orders",
            "Baskets, orders and refunds",
            "Stores",
            "26.52.0",
            "26.52.3",
            Test,
            Good,
            7200,
            220940,
            &[("Refund part of an order", "Marcus", 14400)],
        ),
        one(
            "payments",
            "Cards, settlement and receipts",
            "Payments",
            "26.49.1",
            "26.51.0",
            Canary,
            Held,
            108000,
            78300,
            &[("Retry a settlement once", "Lena", 108000)],
        ),
        one("search", "Finds products and pages", "Stores", "26.51.2", "26.51.2", Settled, Good, 176400, 130015, &[]),
        one("notices", "Email, text and push messages", "Platform", "26.48.0", "26.48.0", Settled, Good, 691200, 9940, &[]),
        one("loyalty", "Points, tiers and offers", "Payments", "26.50.1", "26.50.1", Settled, Good, 691200, 12105, &[]),
    ]
}

pub fn findings() -> Vec<Finding> {
    let one = |id: &str, title: &str, service: &str, found: i64, when_to_fix, body: &[&str], steps: &[&str]| Finding {
        id: s(id),
        title: s(title),
        service: s(service),
        found: ago(found),
        when_to_fix,
        body: body.iter().map(|x| s(x)).collect(),
        steps: steps.iter().map(|x| s(x)).collect(),
    };
    vec![
        one(
            "open-redirect",
            "A sign-out link can send people to another site",
            "identity",
            7200,
            When::Now,
            &[
                "The sign-out page follows any address in its return field. Someone could send a link that starts on our domain and ends on theirs.",
                "The build in canary has the same behaviour, so releasing it does not help.",
            ],
            &[
                "Compare the return address with the app's registered list.",
                "Send people to the app's home page when it is not on the list.",
                "Release identity through canary again.",
            ],
        ),
        one(
            "stale-image",
            "The base image is four months old",
            "catalogue",
            108000,
            When::Soon,
            &["Three packages in the image have fixes we have not taken. None is reachable from the network today."],
            &["Move to this month's base image.", "Run the stock import once in test, because it uses one of the three packages."],
        ),
        one(
            "wide-role",
            "The reporting role can write to orders",
            "orders",
            259200,
            When::Soon,
            &["The role was given write access for a migration in October and kept it."],
            &["Take write access away from the role.", "Check that the nightly report still runs."],
        ),
        one(
            "quiet-log",
            "Refused sign-ins are not logged with a reason",
            "gateway",
            691200,
            When::Later,
            &["The log records that a request was refused but not why, which makes a support call slower than it needs to be."],
            &["Add the reason to the log line.", "Leave the person's address out of it."],
        ),
    ]
}
