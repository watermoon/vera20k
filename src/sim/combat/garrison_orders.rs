//! Opt-in orders for an occupied post. No change to stock garrisons.
use super::combat_weapon::{self, WeaponRecord};
use crate::rules::{object_type::ObjectType, ruleset::RuleSet};
use crate::sim::{
    command::GarrisonOrder, entity_store::EntityStore, game_entity::GameEntity,
    intern::StringInterner, movement::ground_pose::object_get_coords, passenger::GarrisonOrders,
    world::Simulation,
};
use crate::util::fixed_math::RA2_LOGIC_FRAMES_PER_SECOND;

#[derive(Clone, Copy, Debug)]
pub struct Post {
    pub id: u64,
    pub center: [i32; 3],
    pub orders: GarrisonOrders,
    pub count: i32,
    pub capacity: i32,
    pub limit: u8,
    pub maximum: u8,
    pub shortest: u8,
    pub reaction: u8,
    pub remaining: u32,
}

pub fn post(sim: &Simulation, rules: &RuleSet, id: u64) -> Option<Post> {
    let entities = sim.entities();
    let e = entities.get(id)?;
    if !entities.is_live_on_map(id) || sim.session().current_house()? != e.owner() {
        return None;
    }
    let obj = sim.interner().object_type(e.type_ref(), rules)?;
    let cfg = obj.tactical_garrison?;
    if !combat_weapon::is_occupied(e, obj) {
        return None;
    }
    let team = e.passenger_role().occupants();
    let orders = team.orders;
    let (shortest, maximum) = spans(e, entities, rules, sim.interner())?;
    let center = object_get_coords(e, false, sim.resolved_terrain());
    Some(Post {
        id,
        center: [center.x, center.y, center.z],
        orders,
        count: team.count(),
        capacity: obj.max_number_occupants as i32,
        limit: orders.limit.or(cfg.limit).unwrap_or(maximum).min(maximum),
        maximum,
        shortest,
        reaction: orders.reaction.unwrap_or(cfg.reaction),
        remaining: orders.seconds_left(sim.session().binary_frame()),
    })
}

pub(crate) fn issue(sim: &mut Simulation, rules: &RuleSet, id: u64, order: GarrisonOrder) {
    let Some(info) = post(sim, rules, id) else {
        return;
    };
    let now = sim.session().binary_frame();
    let Some(e) = sim.substrate.entities.get_mut(id) else {
        return;
    };
    let o = &mut e.passenger_role_mut().occupants_mut().orders;
    match order {
        GarrisonOrder::Range(n) if (1..=info.maximum).contains(&n) => o.limit = Some(n),
        GarrisonOrder::Reaction(v) if v <= 2 => o.reaction = Some(v),
        GarrisonOrder::QuietSeconds(s) if (1..=86400).contains(&s) => {
            o.permanent = false;
            o.until = Some(now.wrapping_add(s * RA2_LOGIC_FRAMES_PER_SECOND));
        }
        GarrisonOrder::Permanent => {
            o.permanent = true;
            o.until = None;
        }
        GarrisonOrder::Resume => {
            o.permanent = false;
            o.until = None;
        }
        GarrisonOrder::Reset => {
            *o = GarrisonOrders {
                spotted: o.spotted,
                ..Default::default()
            };
        }
        _ => return,
    }
    if o.spotted {
        o.react(info.reaction, 2, now);
    }
    log::info!("Garrison order building={id} frame={now} order={order:?}");
}

fn gun<'a>(
    id: u64,
    entities: &EntityStore,
    rules: &'a RuleSet,
    interner: &StringInterner,
) -> Option<WeaponRecord<'a>> {
    let e = entities.get(id)?;
    let ty = interner.object_type(e.type_ref(), rules)?;
    combat_weapon::occupant_weapon_record(ty, e.veterancy.rank())
}

fn spans(
    e: &GameEntity,
    entities: &EntityStore,
    rules: &RuleSet,
    interner: &StringInterner,
) -> Option<(u8, u8)> {
    let mut min = 255u8;
    let mut max = 0u8;
    for id in e.passenger_role().occupants().ids() {
        if let Some(w) = gun(*id, entities, rules, interner).and_then(|record| record.weapon(rules))
        {
            let n = (w.range_leptons / 256).clamp(0, 255) as u8;
            min = min.min(n);
            max = max.max(n);
        }
    }
    (max > 0).then_some((min, max))
}

pub(super) fn reach(
    e: &GameEntity,
    obj: &ObjectType,
    entities: &EntityStore,
    rules: &RuleSet,
    interner: &StringInterner,
) -> Option<i32> {
    let policy = obj.tactical_garrison?;
    let (_, max) = spans(e, entities, rules, interner)?;
    Some(i32::from(
        e.passenger_role()
            .occupants()
            .orders
            .limit
            .or(policy.limit)
            .unwrap_or(max)
            .min(max),
    ))
}

pub(super) fn distance2(a: &GameEntity, b: &GameEntity) -> i64 {
    let a = object_get_coords(a, false, None);
    let b = object_get_coords(b, false, None);
    (i64::from(a.x) - i64::from(b.x)).pow(2) + (i64::from(a.y) - i64::from(b.y)).pow(2)
}

pub(super) fn firing_port<'a>(
    house: &GameEntity,
    target: &GameEntity,
    entities: &EntityStore,
    rules: &'a RuleSet,
    interner: &StringInterner,
    now: u32,
) -> Option<WeaponRecord<'a>> {
    let team = house.passenger_role().occupants();
    let distance = distance2(house, target);
    let n = team.ids().len();
    for step in 0..n {
        let port = (team.fire_index().max(0) as usize + step) % n;
        let id = team.ids()[port];
        let Some(mut record) = gun(id, entities, rules, interner) else {
            continue;
        };
        let Some(w) = record.weapon(rules) else {
            continue;
        };
        if w.range_leptons <= 0 || distance > i64::from(w.range_leptons).pow(2) {
            continue;
        }
        if w.tactical.is_some() && !entities.get(id)?.infantry.as_ref()?.tactical.ready(now) {
            continue;
        }
        record.air_garrison = Some(super::GarrisonSnapshot {
            fire_index: port as i32,
            occupant_count: n as i32,
        });
        return Some(record);
    }
    None
}

pub fn hidden(e: &GameEntity, obj: &ObjectType) -> bool {
    obj.tactical_garrison
        .is_some_and(|policy| policy.detect_cells > 0)
        && combat_weapon::is_occupied(e, obj)
        && !e.passenger_role().occupants().orders.spotted
}

/// Shared knowledge for the opposing side. Entry uses the entering unit's
/// position and the witness's sight. Later checks use the post's centre.
pub(crate) fn observe(sim: &mut Simulation, id: u64, rules: &RuleSet, entry: Option<u64>) {
    use crate::map::entities::EntityCategory;
    let Some(house) = sim.entities().get(id) else {
        return;
    };
    if house.passenger_role().occupants().count() == 0 {
        return;
    }
    let Some(obj) = sim.interner().object_type(house.type_ref(), rules) else {
        return;
    };
    if !hidden(house, obj) {
        return;
    }
    let Some(cfg) = obj.tactical_garrison else {
        return;
    };
    let entering = entry.and_then(|p| sim.entities().get(p));
    let owner = entering.unwrap_or(house).owner();
    let detected = sim.entities().iter_sorted().any(|(other, unit)| {
        if !matches!(
            unit.category(),
            EntityCategory::Unit | EntityCategory::Infantry | EntityCategory::Aircraft
        ) || !sim.entities().is_live_on_map(other)
            || unit.owner() == owner
            || sim
                .house_alliances()
                .is_allied(sim.interner(), unit.owner(), owner)
        {
            return false;
        }
        if distance2(house, unit) <= (i64::from(cfg.detect_cells) * 256).pow(2) {
            return true;
        }
        let Some(pax) = entering else { return false };
        let Some(ty) = sim.interner().object_type(unit.type_ref(), rules) else {
            return false;
        };
        ty.sight > 0 && distance2(pax, unit) <= (i64::from(ty.sight) * 256).pow(2)
    });
    if detected && let Some(house) = sim.substrate.entities.get_mut(id) {
        house.passenger_role_mut().occupants_mut().orders.react(
            cfg.reaction,
            2,
            sim.session.binary_frame(),
        );
    }
}
