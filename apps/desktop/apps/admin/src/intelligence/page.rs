//! Apps, AI models: the connections to whoever runs models, the models, the role each plays, the features that use
//! them, what is allowed, every call, and the settings behind all of it.

use super::{connections, features, offers, or_nothing, policies, roles, setup, turning, usage};
use crate::{common::*, module::find_asked};
use ows_api::models::{
    ConnectionList, ConnectionListInput, FeatureList, FeatureListInput, ModelList, ModelListInput,
    PolicyGet, PolicyGetInput, PolicyGetOutput as Policy, PresetList, PresetListInput, RoleList,
    RoleListInput, connection_list::Connection, feature_list::Feature, model_list::Model,
    preset_list::Preset, role_list::Role, usage_list::Usage,
};
use std::collections::BTreeMap;

pub struct Intelligence {
    pub(super) offers: Entity<Records<Model>>,
    pub(super) calls: Entity<Records<Usage>>,
    pub(super) limits: Entity<Settings>,
    advanced: Entity<Settings>,
    /// How many features the quick set-up has just turned on, said until the person goes on.
    pub(super) enabled: Option<usize>,
    /// How long the tests here took, by connection, address and route, so that two routes can be held side by side.
    pub(super) took: BTreeMap<(String, String), BTreeMap<String, i64>>,
}
#[derive(Clone)]
pub struct Read {
    pub(super) connections: Vec<Connection>,
    pub(super) models: Vec<Model>,
    pub(super) presets: Vec<Preset>,
    /// Empty until a model answers.
    pub(super) roles: Vec<Role>,
    pub(super) features: Vec<Feature>,
    pub(super) policy: Policy,
}
impl Made for Intelligence {
    fn new(window: &mut Window, cx: &mut Context<Board<Self>>) -> Self {
        Self {
            offers: offers::list(window, cx),
            calls: usage::list(window, cx),
            limits: policies::limits(window, cx),
            advanced: Settings::of_module("models", &[], window, cx),
            enabled: None,
            took: BTreeMap::new(),
        }
    }
}
impl Read {
    pub(super) fn from(api: &Api) -> Answer<Self> {
        Ok(Self {
            connections: or_nothing(api.call::<ConnectionList>(&ConnectionListInput {}))?,
            models: or_nothing(api.call::<ModelList>(&ModelListInput::default()))?,
            presets: or_nothing(api.call::<PresetList>(&PresetListInput {}))?,
            roles: or_nothing(api.call::<RoleList>(&RoleListInput {}))?.roles,
            features: or_nothing(api.call::<FeatureList>(&FeatureListInput {}))?.features,
            policy: or_nothing(api.call::<PolicyGet>(&PolicyGetInput {}))?,
        })
    }
}
/// Whether the person may go the whole way from a connection to the features that use it.
pub fn may_set_up(cx: &App) -> bool {
    Known::may("models.connections.manage", cx) && may_choose(cx) && may_turn(cx)
}
/// Whether the person may change which model does what and what it may cost.
pub(super) fn may_choose(cx: &App) -> bool {
    Known::may("models.budget.manage", cx)
}
pub(super) fn may_turn(cx: &App) -> bool {
    Known::may("models.features.manage", cx)
}

impl Sheet for Intelligence {
    type Read = Read;
    const FOLLOWS: &'static [&'static str] = &["models."];

    fn read(&self, _: &Route, _: &App) -> Reading<Read> {
        reading(Read::from)
    }
    fn title(&self, _: Option<&Read>, cx: &App) -> SharedString {
        cx.text("admin.models.title")
    }
    fn tabs(&self, read: &Read) -> Vec<(&'static str, &'static str)> {
        let mut tabs = Vec::new();
        if !read.roles.is_empty() {
            tabs.push(("roles", "admin.models.tab.roles"));
        }
        tabs.extend([
            ("connections", "admin.models.tab.connections"),
            ("models", "admin.models.tab.models"),
            ("features", "admin.models.tab.features"),
            ("policies", "admin.models.tab.policies"),
            ("usage", "admin.models.tab.usage"),
            ("advanced", "admin.models.tab.advanced"),
        ]);
        tabs
    }
    fn actions(board: &Board<Self>, read: &Read, cx: &mut Context<Board<Self>>) -> Parts {
        let has_models = read.models.iter().any(|model| model.enabled);
        match board.tab() {
            "roles" | "features" if has_models && !read.roles.is_empty() && may_set_up(cx) => {
                vec![first("set-up", "admin.models.setup.open", cx, setup::begin)]
            }
            // The first connection is made with help, which the page offers itself.
            "connections" if Known::is_deployment(cx) => {
                let label = "admin.models.connections.add";
                let make = if read.connections.is_empty() {
                    also("connect", label, cx, connections::add)
                } else {
                    first("connect", label, cx, connections::add)
                };
                vec![make]
            }
            _ => vec![],
        }
    }
    fn draw(
        board: &Board<Self>,
        read: &Read,
        _: &mut Window,
        cx: &mut Context<Board<Self>>,
    ) -> Body {
        match board.tab() {
            "connections" => Body::Parts(connections::draw(board, read, cx)),
            "models" => filling(
                vec![lead("admin.models.models.lead", cx)],
                board.sheet.offers.clone(),
            ),
            "features" => {
                let done = board.sheet.enabled.map(|count| setup::draw_done(count, cx));
                let mut parts: Parts = done.into_iter().collect();
                parts.extend(features::draw(board, read, cx));
                Body::Parts(parts)
            }
            "advanced" => Body::Parts(vec![board.sheet.advanced.clone().into_any_element()]),
            "policies" => Body::Parts(policies::draw(board, read, cx)),
            "usage" => filling(
                vec![
                    lead("admin.models.usage.lead", cx),
                    lead("admin.models.usage.outside", cx),
                ],
                board.sheet.calls.clone(),
            ),
            _ => {
                let done = board.sheet.enabled.map(|count| setup::draw_done(count, cx));
                let mut parts: Parts = done.into_iter().collect();
                parts.extend(roles::draw(board, read, cx));
                Body::Parts(parts)
            }
        }
    }
    /// What the web keeps in tabs of this page and has pages of its own here is found by the same address.
    fn went(board: &mut Board<Self>, window: &mut Window, cx: &mut Context<Board<Self>>) {
        board.sheet.enabled = None;
        let page = match (board.at.part(0), board.at.part(1)) {
            (Some("learning" | "feedback"), _) => "models.learning",
            (Some("releases"), _) => "models.releases",
            (Some(tab @ ("roles" | "features")), Some("setup")) if may_set_up(cx) => {
                let feature = board.at.part(2).map(str::to_owned);
                let tab = tab.to_owned();
                // The set-up is a dialog over the tab, which is the place that stays.
                board.at = Route::of([tab.as_str()]);
                return match feature {
                    Some(feature) => turning::set_up(board, feature, window, cx),
                    None => setup::begin(board, window, cx),
                };
            }
            (Some(_), _) => {
                // A link to a setting of this module leads here, and the list finds it.
                return find_asked(&board.at, &board.sheet.advanced, window, cx);
            }
            _ => return,
        };
        window.defer(cx, move |window, cx| go(page, window, cx));
    }
    fn again(&mut self, cx: &mut Context<Board<Self>>) {
        self.offers.update(cx, |list, cx| list.again(cx));
        self.calls.update(cx, |list, cx| list.again(cx));
        Known::refresh(cx);
    }
}
