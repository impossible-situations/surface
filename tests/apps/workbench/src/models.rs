use serde::{Deserialize, Serialize};
use surface::Model;
use surface::view::{Moment, Money};

surface::view::names! { pub enum Icon { Layers = "layers", Rocket = "rocket", Activity = "activity", ShieldAlert = "shield-alert", KeyRound = "key-round", Blocks = "blocks", Box = "box" } }

macro_rules! model { ($($i:item)*) => { $( #[derive(Model, Serialize, Deserialize, Clone, Debug, Default, PartialEq)] #[serde(default)] $i )* } }
macro_rules! choice { ($($i:item)*) => { $( #[derive(Model, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)] #[serde(rename_all = "snake_case")] $i )* } }

choice! {
    pub enum Source { #[default] Const, From, FromMap }
    pub enum Auth { #[default] ClientSecretBasic, PrivateKeyJwt }
    pub enum Status { #[default] Waiting, Deploying, Deployed }
    pub enum Stage { #[default] Settled, Test, Canary, Live }
    pub enum Health { #[default] Good, Held, Failing }
    pub enum When { #[default] Later, Soon, Now }
    pub enum Turn { #[default] Next, Now, Done }
    pub enum Placement { #[default] Test, LiveNorth, LiveSouth }
}
model! {
    pub struct Pair { pub id: String, pub key: String, pub value: String }
    pub struct Rule { pub id: String, pub claim: String, pub kind: Source, pub value: String, pub from: String, pub pairs: Vec<Pair> }
    pub struct Client { pub name: String, pub public: bool, pub auth: Auth, pub grants: Vec<String>, pub id_token_on_refresh: bool, pub rules: Vec<Rule>, pub error: String }
    pub struct ClientPage { pub title: String, pub reserved: Vec<String>, pub grant_types: Vec<String>, pub draft: Client }

    pub struct Build { pub id: String, pub service: String, pub version: String, pub change: String, pub config: bool }
    pub struct Ship { pub placement: Placement, pub reason: String, pub scheduled: bool, pub at: String, pub zone: String, pub builds: Vec<Build>, pub error: String }
    pub struct Member { pub id: String, pub unit: String, pub status: Status, pub note: String }
    pub struct RolloutPage { pub title: String, pub every: String, pub wave: u32, pub refusal: String, pub held: String, pub units: Vec<String>, pub waves: Vec<Wave>, pub members: Vec<Member> }
    pub struct Wave { pub name: String, pub about: String, pub state: Turn }
    pub struct Commit { pub what: String, pub who: String, pub at: Moment }
    pub struct Service { pub id: String, pub name: String, pub about: String, pub team: String, pub live: String, pub next: String, pub stage: Stage, pub health: Health, pub changed: Moment, pub cost: Money, pub commits: Vec<Commit> }
    pub struct ServicesPage { pub title: String, pub query: String, pub open: String, pub count: u32, pub services: Vec<Service>, pub here: Service }
    pub struct Finding { pub id: String, pub title: String, pub service: String, pub found: Moment, pub when_to_fix: When, pub body: Vec<String>, pub steps: Vec<String> }
    pub struct FindingsPage { pub title: String, pub open: String, pub findings: Vec<Finding>, pub here: Finding }
    pub struct PartsPage { pub title: String, pub when: Moment, pub cost: Money, pub many: u32 }
    pub struct Person { pub id: String, pub name: String, pub team: String }
    pub struct People { pub people: Vec<Person> }
    pub struct Outer {}
    pub struct Link { pub href: String, pub name: String, pub icon: Icon, pub count: u32 }
    pub struct Group { pub name: String, pub links: Vec<Link> }
    pub struct Sidebar { pub path: String, pub brands: Vec<String>, pub groups: Vec<Group> }
    pub struct Palette { pub goes: Vec<Link> }
    pub struct ShipPage { pub title: String, pub zone: String, pub ship: Ship }
}
