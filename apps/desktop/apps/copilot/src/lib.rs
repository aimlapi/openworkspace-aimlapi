//! The person's secretary: Copilot, the assistant one asks, and the Agent, which works for the person on its own.
//! They share a crate because they share their conversations, their decisions and their skills. The page's apps are
//! `modules/copilot/client`.

mod acted;
mod answer;
mod approvals;
mod ask;
mod attach;
mod background;
mod beside;
mod bounds;
mod calls;
mod change;
mod change_details;
mod composer;
mod connected;
mod dictate;
mod drawn;
mod drive;
mod frame;
mod instructions;
mod lines;
mod mailbox;
mod material;
mod memory;
mod mode;
mod notices;
mod on_call;
mod on_screen;
mod order;
mod organize;
mod output;
mod own_model;
mod past;
mod pdf;
mod places;
mod private;
mod profile;
mod proposed;
mod rating;
mod reviewed;
mod rules;
mod said;
mod scheduled;
mod set_up;
mod shown;
mod skill_text;
mod skills;
mod sources;
mod spoken;
mod steps;
mod talk;
mod tasks;
mod turn;
mod visual;
mod voice;
mod wanted;
mod welcome;
mod who;
mod wrong;

mod copilot;
mod own;

use ows_ui::{
    Entry, Route,
    beside::Beside,
    page,
    setup::{Place, SetupPart, Stands},
};

fn texts() {
    // The page's own words, and those only this client says.
    ows_ui::texts::add(
        include_str!(concat!(env!("OUT_DIR"), "/en.json")),
        include_str!(concat!(env!("OUT_DIR"), "/zh-CN.json")),
    );
    ows_ui::texts::add(
        include_str!("../texts/en.json"),
        include_str!("../texts/zh-CN.json"),
    );
}

pub fn copilot() -> Entry {
    texts();
    ows_ui::beside::add(Beside {
        id: "copilot",
        name: "copilot.panelTitle",
        icon: "smart_toy",
        module: "copilot",
        page: page!(beside::Panel),
    });
    Entry {
        id: "copilot",
        name: "copilot.name",
        icon: "smart_toy",
        module: "copilot",
        routes: &["copilot"],
        pinned: true,
        admins: false,
        page: page!(copilot::Copilot),
    }
}

/// Offers the person's own agent on a new computer. The client calls it once, when it starts.
pub fn begin(cx: &mut gpui::App) {
    SetupPart {
        id: "agent",
        name: "copilot.own.name",
        lead: "copilot.own.setup.lead",
        icon: "psychology",
        module: "copilot",
        // Everyone but a guest has one, and what it may do can always be said again.
        stands: |cx| match frame::is_member(cx) {
            true => Stands::Waiting,
            false => Stands::Away,
        },
        place: Place::App(|| Route::of(["agent", "profile"])),
    }
    .add(cx);
}

/// The person's own agent. Guests have none: the page says so.
pub fn agent() -> Entry {
    texts();
    ows_ui::workspace::over(calls::ringing);
    Entry {
        id: "agent",
        name: "copilot.own.name",
        icon: "psychology",
        module: "copilot",
        routes: &["agent"],
        pinned: false,
        admins: false,
        page: page!(own::Own),
    }
}
