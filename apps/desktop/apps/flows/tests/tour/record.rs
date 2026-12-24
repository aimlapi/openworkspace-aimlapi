//! A record of another system that a run refers to, reached from its trace. The service it stands in is registered in
//! the workspace as "Warehouse", and is not asked for anything.

use crate::{Server, begin, choose, edit::make, fill, left_out, needs, own_name, saved};
use ows_ui::{Language, Route, tour::Tour};
use serde_json::{Value, json};
use std::time::Duration;

fn look_at(tour: &mut Tour, connection: &str, record: Option<&str>) {
    let route = Route::of(["flows", "external-ref"]).with("connection", connection);
    let route = match record {
        Some(record) => route.with("record", record),
        None => route,
    };
    tour.update(|window, cx| ows_ui::open(route, window, cx));
}

fn record(look: &str, language: Language) {
    let Some(mut tour) = begin("flows-record", look, language) else {
        return;
    };
    let server = Server::new();
    let connections = server.call("automation.connection.list", json!({}));
    let warehouse = connections.as_array().into_iter().flatten();
    let warehouse = warehouse.clone().find(|one| one["name"] == "Warehouse");
    let connection = warehouse.expect("a service named Warehouse")["id"].clone();
    let connection = connection.as_str().expect("an id").to_owned();

    // The record belongs to the trace of a run.
    let name = own_name("record");
    let step = json!({ "call": "todos.item.create:1@default", "with": { "title": name } });
    let flow = server.flow(&name, json!({}), json!([{ "task": step }]));
    let run = server.run(&flow);
    server.ended(&run);
    let traces = server.call("automation.trace.list", json!({ "flowRunId": run }));
    let correlation = traces["traces"][0]["correlationId"].clone();
    let id = own_name("order").replace(' ', "-");
    server.call(
        "automation.externalRef.upsert",
        json!({
            "connectionId": connection, "recordId": id, "recordType": "order", "systemName": "Warehouse",
            "displayLabel": "Order 4711", "field": "total", "href": "https://warehouse.example/orders/4711",
            "lastSeenStatus": "Picked", "correlationId": correlation,
        }),
    );
    let trace = Route::of(["flows", "traces"])
        .with("correlation", correlation.as_str().expect("a correlation"));
    tour.update(|window, cx| ows_ui::open(trace, window, cx));
    let line = format!("record {id}");
    tour.wait(&line);
    tour.shot("touched");
    tour.click(&line);
    tour.wait("record");
    tour.pass(Duration::from_millis(500));
    tour.shot("cited");

    // The way out, and the way back to the trace.
    tour.opened();
    tour.click("open-record");
    assert_eq!(tour.opened(), ["https://warehouse.example/orders/4711"]);
    tour.click("open-trace");
    tour.wait(&line);
    tour.click(&line);
    tour.wait("record");

    fill(&mut tour, "record-status", "Shipped");
    tour.click("save-status");
    tour.wait("status-saved");
    tour.pass(Duration::from_millis(500));
    tour.shot("updated");
    let resolved = server.call(
        "automation.externalRef.resolveAnchor",
        json!({ "connectionId": connection, "recordId": id }),
    );
    assert_eq!(resolved["reference"]["lastSeenStatus"], "Shipped");

    // What cannot be shown says so.
    look_at(&mut tour, &connection, Some("nobody-knows-this"));
    tour.wait("record-refused");
    tour.shot("not-found");
    look_at(&mut tour, &connection, None);
    tour.wait_gone("record-refused");
    tour.shot("incomplete");
    server.forget_tasks(&name);
    server.remove(&flow);
}

/// A record on a service that only another person may use, who administers the workspace: `OWS_TOUR_OTHER_COOKIE` is
/// theirs. An administrator is refused no record, so that this tour goes only with the session of somebody else.
fn closed(look: &str, language: Language) {
    let Some(cookie) = needs("flows-closed", look, "OWS_TOUR_OTHER_COOKIE") else {
        return;
    };
    let Some(service) = needs("flows-closed", look, "OWS_TOUR_DATA") else {
        return;
    };
    let cookie = std::fs::read_to_string(cookie).expect("OWS_TOUR_OTHER_COOKIE names a file");
    let theirs = Server::with(cookie.trim());
    let administers = theirs
        .0
        .call_value("automation.admin.connection.list", &json!({}));
    if administers.is_err() {
        let why = "the other person does not administer the workspace";
        return left_out("flows-closed", look, why);
    }
    let them: Value = theirs.0.get("/workspace-api/session").expect("a session");
    let made = theirs.call(
        "automation.admin.connection.create",
        json!({
            "name": own_name("closed"), "description": "Is not asked", "address": service,
            "proof": { "kind": "signed" },
            "operations": [{ "name": "orders.list", "method": "GET", "path": "/orders", "description": "Lists the orders" }],
            "users": { "people": [them["principal"]["user"]["id"]] }, "data": { "kinds": ["input"] },
        }),
    );
    let connection = made["id"].as_str().expect("an id");
    let record =
        json!({ "connectionId": connection, "recordId": "4711", "displayLabel": "Order 4711" });
    theirs.call("automation.externalRef.upsert", record);
    if let Some(mut tour) = begin("flows-closed", look, language) {
        look_at(&mut tour, connection, Some("4711"));
        tour.wait("record-refused");
        tour.shot("refused");
    }
    let gone = json!({ "id": connection });
    theirs.call("automation.admin.connection.remove", gone);
}

/// A mention of the person in a chat platform they linked their account to, and what an event says of itself.
fn linked(look: &str, language: Language) {
    let Some(mut tour) = begin("flows-linked", look, language) else {
        return;
    };
    let server = Server::new();
    let sources = server.call("identity.platform.mentionsource.list", json!({}));
    let Some(source) = sources.as_array().and_then(|all| all.first()) else {
        return left_out(
            "flows-linked",
            look,
            "whoever tours it linked no chat account",
        );
    };
    let name = make(&mut tour, "linked");
    choose(
        &mut tour,
        "starter-kind",
        &language.text("flows.catalog.event"),
    );
    let event = "identity.platform.ownmention.received";
    tour.wait("search-steps");
    tour.write(event);
    tour.pass(Duration::from_millis(400));
    tour.wait(&format!("entry {event}"));
    tour.click(&format!("entry {event}"));
    tour.wait("linked");
    let named = source["name"].as_str().expect("a name");
    choose(&mut tour, "linked", named);
    fill(&mut tour, "contains", "approved");
    saved(&mut tour);
    tour.click("details");
    if tour.sees("technical") {
        tour.click("technical");
    }
    tour.pass(Duration::from_millis(300));
    tour.shot("mention");
    let (id, _, definition) = server.definition(&name);
    assert_eq!(
        definition["document"]["metadata"]["ownMention"],
        json!({ "target": source["id"], "contains": "approved" })
    );
    server.remove(&id);
}

walks!(record, closed, linked);
