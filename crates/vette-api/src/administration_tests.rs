//! Case administration through whole logins. db/test.sh runs these after
//! db/tests/policies.sql, where ada is an administrator.

use std::collections::HashMap;

use axum::http::StatusCode;
use serde_json::{Value, json};
use vette_core::{Action, Event};

use crate::login_tests::{Browser, Idp, body, owner};

async fn sign_in_everyone(idp: &Idp) {
    for person in ["alice", "lee", "lou", "rita"] {
        Browser::of(person, idp).await;
    }
}

/// Opens a case as ada and returns its address.
async fn open(ada: &mut Browser, reference: &str, lead: &str) -> String {
    let case = json!({ "reference": reference, "title": "Harbour Street", "lead": lead });
    let (status, answer) = ada.change("POST", "/api/cases", case).await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    format!("/api/cases/{}", answer["id"].as_str().unwrap())
}

async fn case(browser: &mut Browser, list: &str, reference: &str) -> Option<Value> {
    let cases = body(browser.get(list).await).await;
    cases.as_array().unwrap().iter().find(|case| case["reference"] == reference).cloned()
}

fn members(case: &Value) -> Vec<(&str, &str)> {
    let members = case["members"].as_array().unwrap().iter();
    members.map(|m| (m["subject"].as_str().unwrap(), m["role"].as_str().unwrap())).collect()
}

#[tokio::test]
#[ignore = "needs Postgres"]
async fn an_administrator_opens_a_case_and_its_lead_runs_it() {
    let idp = Idp::start().await;
    sign_in_everyone(&idp).await;
    let mut ada = Browser::of("ada", &idp).await;
    assert_eq!(body(ada.get("/api/me").await).await["administrator"], true);
    let found = body(ada.get("/api/people?q=LEE").await).await;
    assert_eq!(found, json!([{ "subject": "lee", "username": "lee", "name": "lee example" }]));

    let address = open(&mut ada, "R-1", "lee").await;
    let seen = case(&mut ada, "/api/administration/cases", "R-1").await.unwrap();
    assert_eq!(members(&seen), [("lee", "lead")]);
    assert!(seen.get("chain").is_none(), "administrators do not see custody records");
    assert!(case(&mut ada, "/api/cases", "R-1").await.is_none());

    let mut lee = Browser::of("lee", &idp).await;
    let rita = format!("{address}/members/rita");
    for role in ["analyst", "reviewer"] {
        let (status, answer) = lee.change("PUT", &rita, json!({ "role": role })).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{answer}");
    }
    let seen = case(&mut lee, "/api/cases", "R-1").await.unwrap();
    assert_eq!(members(&seen), [("lee", "lead"), ("rita", "reviewer")]);
    let chain: Vec<_> = seen["chain"].as_array().unwrap().iter().collect();
    let told: Vec<_> = chain.iter().map(|r| (&r["action"], &r["actor"], &r["member"])).collect();
    let (ada_name, lee_name, rita_name) =
        (&json!("ada example"), &json!("lee example"), &json!("rita example"));
    assert_eq!(
        told,
        [
            (&json!("case_opened"), ada_name, &Value::Null),
            (&json!("member_added"), ada_name, lee_name),
            (&json!("member_added"), lee_name, rita_name),
            (&json!("member_removed"), lee_name, rita_name),
            (&json!("member_added"), lee_name, rita_name),
        ]
    );
    assert_eq!(chain[4]["role"], "reviewer");

    let mut person = Browser::of("rita", &idp).await;
    assert!(case(&mut person, "/api/cases", "R-1").await.is_some());
    assert_eq!(lee.change("DELETE", &rita, Value::Null).await.0, StatusCode::NO_CONTENT);
    assert!(case(&mut person, "/api/cases", "R-1").await.is_none(), "access ends at once");

    // What a verifier reads later must be what vette-core understands.
    let bodies: Vec<String> = sqlx::query_scalar(
        "select body from custody_events e join cases c on c.id = e.case_id
         where reference = 'R-1' order by seq",
    )
    .fetch_all(&owner().await)
    .await
    .unwrap();
    let events: Vec<Event> = bodies.iter().map(|b| serde_json::from_str(b).unwrap()).collect();
    assert_eq!((events.len(), events[0].actor.as_str()), (6, "ada"));
    assert_eq!(events[5].action, Action::MemberRemoved { subject: "rita".into() });
}

#[tokio::test]
#[ignore = "needs Postgres"]
async fn refusals_say_why_and_change_nothing() {
    let idp = Idp::start().await;
    sign_in_everyone(&idp).await;
    let mut ada = Browser::of("ada", &idp).await;
    let address = open(&mut ada, "R-2", "lee").await;
    let lee = Browser::of("lee", &idp).await;
    let rita = Browser::of("rita", &idp).await;
    let mut people = HashMap::from([("ada", ada), ("lee", lee), ("rita", rita)]);
    let to = |person: &str| format!("{address}/members/{person}");
    let new = |reference: &str, title: &str, lead: &str| json!({ "reference": reference, "title": title, "lead": lead });
    let nowhere = "/api/cases/00000000-0000-0000-0000-0000000000ff/members/lou";
    let role = json!({ "role": "analyst" });
    let long = "x".repeat(201);

    for (person, method, path, sent, status, why) in [
        ("rita", "POST", "/api/cases", new("R-3", "x", "lee"), 403, "forbidden"),
        ("ada", "POST", "/api/cases", new("R-2", "x", "lee"), 409, "reference_taken"),
        ("ada", "POST", "/api/cases", new("R-3", "x", "ada"), 403, "forbidden"),
        ("ada", "POST", "/api/cases", new("R-3", "x", "nobody"), 404, "unknown_person"),
        ("ada", "POST", "/api/cases", new("R-3", "  ", "lee"), 422, "bad_text"),
        ("ada", "POST", "/api/cases", new("R-3", &long, "lee"), 422, "bad_text"),
    ] {
        let (got, answer) = people.get_mut(person).unwrap().change(method, path, sent).await;
        assert_eq!((got.as_u16(), answer["error"].as_str()), (status, Some(why)), "{path}");
    }
    for (person, method, path, status, why) in [
        ("ada", "PUT", to("ada"), 403, "forbidden"),
        ("ada", "PUT", to("nobody"), 404, "unknown_person"),
        ("ada", "PUT", nowhere.into(), 404, "not_found"),
        ("lee", "DELETE", to("lou"), 404, "not_found"),
        ("lee", "DELETE", to("lee"), 409, "last_lead"),
        ("rita", "PUT", to("lou"), 404, "not_found"),
    ] {
        let (got, answer) =
            people.get_mut(person).unwrap().change(method, &path, role.clone()).await;
        assert_eq!((got.as_u16(), answer["error"].as_str()), (status, Some(why)), "{path}");
    }
    let [Some(ada), Some(lee), Some(rita)] = people.get_disjoint_mut(["ada", "lee", "rita"]) else {
        unreachable!()
    };
    assert_eq!(lee.change("PUT", &to("rita"), role.clone()).await.0, StatusCode::NO_CONTENT);
    assert_eq!(lee.change("PUT", &to("rita"), role.clone()).await.1["error"], "already_member");
    assert_eq!(rita.change("PUT", &to("lou"), role).await.0, StatusCode::FORBIDDEN);
    assert_eq!(rita.get("/api/people?q=lou").await.status(), StatusCode::FORBIDDEN);
    assert_eq!(rita.get("/api/administration/cases").await.status(), StatusCode::FORBIDDEN);

    let seen = case(lee, "/api/cases", "R-2").await.unwrap();
    assert_eq!(seen["chain"].as_array().unwrap().len(), 3);
    assert!(case(ada, "/api/administration/cases", "R-3").await.is_none());
}

#[tokio::test]
#[ignore = "needs Postgres"]
async fn simultaneous_changes_take_turns_and_a_lead_always_remains() {
    let idp = Idp::start().await;
    sign_in_everyone(&idp).await;
    let mut ada = Browser::of("ada", &idp).await;
    let address = open(&mut ada, "R-4", "lee").await;
    let to = |person: &str| format!("{address}/members/{person}");
    let mut lee = [
        Browser::of("lee", &idp).await,
        Browser::of("lee", &idp).await,
        Browser::of("lee", &idp).await,
    ];
    let [a, b, c] = &mut lee;
    let (lou, rita, alice) = (to("lou"), to("rita"), to("alice"));
    let done = tokio::join!(
        a.change("PUT", &lou, json!({ "role": "lead" })),
        b.change("PUT", &rita, json!({ "role": "auditor" })),
        c.change("PUT", &alice, json!({ "role": "analyst" })),
    );
    assert_eq!([done.0.0, done.1.0, done.2.0], [StatusCode::NO_CONTENT; 3]);

    let mut other = Browser::of("lou", &idp).await;
    let lee_address = to("lee");
    let (first, second) = tokio::join!(
        a.change("DELETE", &lou, Value::Null),
        other.change("DELETE", &lee_address, Value::Null),
    );
    let mut statuses = [first.0.as_u16(), second.0.as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses[0], 204, "one of the two leads removes the other");
    assert!([403, 404].contains(&statuses[1]), "and the other is too late: {statuses:?}");
    let seen = case(&mut ada, "/api/administration/cases", "R-4").await.unwrap();
    assert_eq!(members(&seen).iter().filter(|(_, role)| *role == "lead").count(), 1);
}
