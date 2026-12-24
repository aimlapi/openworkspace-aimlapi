//! What a meeting does together: polls, quizzes, questions, the agenda and whose turn it is.

use super::*;

/// The panel by its button on the bar, or from the menu where the bar has no room for it.
pub fn panel(tour: &mut Tour, name: &str) {
    tour.wait("leave");
    if tour.sees(name) {
        tour.click(name);
    } else {
        tour.click("more");
        tour.pass(Duration::from_millis(300));
        tour.click(&format!("more {name}"));
    }
    tour.wait("close-panel");
    tour.pass(Duration::from_millis(300));
}

/// Scrolls the panel to something in it.
pub fn bring(tour: &mut Tour, name: &str) {
    for step in 0..40 {
        if tour.sees(name) {
            return tour.bring(name);
        }
        tour.scroll("panel", if step < 15 { 180. } else { -180. });
        tour.pass(Duration::from_millis(60));
    }
    tour.wait(name);
}

pub fn fill(tour: &mut Tour, field: &str, text: &str) {
    tour.click(field);
    tour.write(text);
}

/// The only poll or quiz with this question.
fn poll(api: &Api, call: &str, question: &str) -> Value {
    let read = api
        .call_value("meet.poll.get", &json!({ "call": call }))
        .unwrap();
    let all = read["polls"].as_array().unwrap();
    let found = all.iter().find(|poll| poll["question"] == question);
    found
        .cloned()
        .unwrap_or_else(|| panic!("{question}: {read}"))
}

/// Grace marks these answers, by their place.
/// Grace votes, and it is waited for what moves the choices further down.
fn votes(tour: &mut Tour, grace: &Other, question: &str, places: &[usize]) {
    let poll = poll(&grace.api, &grace.id, question);
    let choices: Vec<_> = places.iter().map(|at| &poll["options"][at]["id"]).collect();
    let input = json!({ "call": grace.id, "poll": poll["id"], "options": choices });
    grace.asks("meet.poll.vote", input);
    for at in places {
        let text = poll["options"][at]["text"].as_str().unwrap();
        tour.wait(&format!("voters {text}"));
    }
}

fn activities(look: &str, language: Language) {
    let Some(place) = Workspace::known() else {
        return;
    };
    let ada = place.api("ada");
    let (code, link) = meeting(&ada, "Plans for the spring", "open");
    let grace = Other::joins(place.api("grace"), &code, &[Control::Camera], false);
    let mut tour = place.tour("activities", look, language, SIZE);
    enter(&mut tour, &link);
    tour.click("join");
    tour.wait(&format!("seen {}", grace.participant));
    panel(&mut tour, "activities");
    tour.wait("new-poll");
    tour.shot("none");

    // A poll with too little in it is not started, and says what is missing.
    let question = "Where do we meet?";
    tour.click("new-poll");
    fill(&mut tour, "question", question);
    fill(&mut tour, "choice 1", "In the library");
    tour.click("start-poll");
    tour.pass(Duration::from_millis(300));
    tour.shot("poll-short");
    fill(&mut tour, "choice 2", "At the lake");
    tour.click("add-choice");
    fill(&mut tour, "choice 3", "Online");
    tour.click("many");
    tour.shot("poll-new");
    tour.click("start-poll");
    tour.wait(&format!("poll {question}"));
    votes(&mut tour, &grace, question, &[1, 2]);
    tour.click("mark At the lake");
    tour.click("vote");
    tour.wait_gone("vote");
    tour.pass(Duration::from_millis(600));
    tour.shot("poll");
    tour.click("close-poll");
    tour.wait_gone("close-poll");
    tour.pass(Duration::from_millis(400));
    tour.shot("poll-closed");
    let closed = poll(&ada, &grace.id, question);
    assert_eq!(closed["state"], "closed");
    assert_eq!(closed["options"][1]["votes"], 2, "{closed}");

    let first = "Who books the room?";
    let second = "Is there a bus?";
    let asks = |text: &str, anonymous: bool| {
        let input = json!({ "call": grace.id, "text": text, "anonymous": anonymous });
        grace.asks("meet.question.submit", input);
    };
    asks(first, false);
    asks(second, true);
    tour.click("tab qa");
    tour.wait(&format!("question {first}"));
    tour.click(&format!("upvote {first}"));
    tour.click(&format!("answer {first}"));
    fill(&mut tour, "the-answer", "Ada, by Friday.");
    tour.shot("question-answer");
    tour.click("settle");
    tour.wait_gone("the-answer");
    tour.click(&format!("hide {second}"));
    tour.click("the-question");
    tour.write("May children come?");
    tour.click("ask-anonymous");
    tour.click("ask-question");
    tour.wait("question May children come?");
    tour.pass(Duration::from_millis(600));
    tour.shot("questions");
    let read = grace
        .api
        .call_value("meet.question.list", &json!({ "call": grace.id }))
        .unwrap();
    let all = read["questions"].as_array().unwrap();
    let of = |text: &str| all.iter().find(|it| it["text"] == text);
    assert_eq!(
        of(first).unwrap()["answerText"],
        "Ada, by Friday.",
        "{read}"
    );
    // What was hidden is gone for the others.
    let second = of(second);
    assert!(second.is_none_or(|it| it["state"] == "hidden"), "{read}");

    let question = "How deep is the lake?";
    tour.click("tab quizzes");
    tour.click("new-poll");
    fill(&mut tour, "question", question);
    fill(&mut tour, "choice 1", "Four metres");
    fill(&mut tour, "choice 2", "Nine metres");
    tour.click("right 2");
    fill(&mut tour, "explained", "It was measured in May.");
    tour.shot("quiz-new");
    tour.click("start-poll");
    tour.wait(&format!("poll {question}"));
    votes(&mut tour, &grace, question, &[0]);
    tour.click("mark Nine metres");
    tour.click("vote");
    tour.wait_gone("vote");
    tour.click("close-poll");
    tour.wait_gone("close-poll");
    tour.pass(Duration::from_millis(500));
    tour.shot("quiz-closed");

    // Whoever raised a hand is called in turn, and the hand is taken down.
    let raises = json!({ "call": grace.id, "raised": true });
    grace.asks("rtc.participant.hand", raises);
    panel(&mut tour, "agenda");
    tour.wait("hand Grace Hopper");
    tour.shot("agenda-hands");
    tour.click("call-next");
    tour.wait_gone("hand Grace Hopper");
    end_for_all(&mut tour);
    tour.wait("over meet.ended.ended");
}

#[test]
#[ignore = "needs a workspace with a media service"]
fn activities_in_the_light() {
    activities("google:light", Language::Chinese);
}
#[test]
#[ignore = "needs a workspace with a media service"]
fn activities_in_the_dark() {
    activities("slack:dark", Language::English);
}

/// Whoever does not host answers, and starts, closes and hides nothing. An agent that listens is told of before one goes
/// in, and in the call.
#[test]
#[ignore = "needs a workspace with a media service"]
fn activities_of_another() {
    let Some(place) = Workspace::known() else {
        return;
    };
    let host = place.api("grace");
    let (code, link) = meeting(&host, "Reading group", "open");
    let grace = Other::joins(host, &code, &[Control::Camera], false);
    let question = "Which book is next?";
    let new = json!({
        "call": grace.id,
        "question": question,
        "options": ["The Tide", "Small Hours"],
        "anonymous": true,
    });
    grace.asks("meet.poll.create", new);
    let listens = stand_in::known();
    if listens {
        let hosts = json!({ "call": grace.id, "hear": true, "notes": true });
        grace.asks("meet.agent.appoint", hosts);
    }
    let mut tour = place.tour("guest", "slack:light", Language::Chinese, SIZE);
    enter(&mut tour, &link);
    tour.wait("join");
    if listens {
        tour.wait("lobby-hears");
        tour.shot("lobby-hears");
    }
    tour.click("join");
    tour.wait(&format!("seen {}", grace.participant));
    if listens {
        tour.wait("agent-hears notes");
    }
    panel(&mut tour, "activities");
    tour.wait(&format!("poll {question}"));
    assert!(!tour.sees("new-poll") && !tour.sees("close-poll"));
    tour.shot("poll-open");
    tour.click("mark Small Hours");
    tour.click("vote");
    tour.wait_gone("vote");
    tour.pass(Duration::from_millis(500));
    tour.shot("poll-voted");
    tour.click("tab qa");
    fill(&mut tour, "the-question", "Is there a paper copy?");
    tour.click("ask-question");
    tour.wait("question Is there a paper copy?");
    assert!(!tour.sees("hide Is there a paper copy?"));
    tour.shot("question");
    grace.asks("rtc.call.end", json!({ "call": grace.id }));
    tour.wait("over meet.ended.ended");
}
