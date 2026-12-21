//! Optional infantry magazine, disengagement and direct-fire accuracy rules.
use super::{AttackerSnapshot, EntityStore, ObjectType, TargetKind, WeaponType, combat_weapon};
use crate::rules::weapon_type::TacticalWeapon;

pub(super) fn ready_shooter(
    entities: &mut EntityStore,
    snap: &AttackerSnapshot,
    obj: &ObjectType,
    garrison: bool,
    port: Option<i32>,
    now: u32,
) -> Option<u64> {
    let id = if garrison {
        combat_weapon::occupant_id_at(entities.get(snap.stable_id)?, obj, port)?
    } else {
        snap.stable_id
    };
    if entities.get(id)?.infantry?.tactical.ready(now) {
        return Some(id);
    }
    if garrison {
        entities
            .get_mut(snap.stable_id)?
            .passenger_role_mut()
            .occupants_mut()
            .advance_fire_index(port);
    }
    None
}

fn accuracy(
    gun: TacticalWeapon,
    distance: u32,
    range: u32,
    covered: bool,
    suppressed: bool,
) -> u32 {
    let range = range.max(1);
    let d = distance.min(range);
    let chance = (u64::from(gun.near_accuracy) * u64::from(range - d)
        + u64::from(gun.far_accuracy) * u64::from(d))
        / u64::from(range);
    (chance as u32)
        .saturating_sub(if covered { gun.cover_penalty } else { 0 })
        .saturating_sub(if suppressed {
            gun.suppressed_penalty
        } else {
            0
        })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn aim(
    entities: &EntityStore,
    shooter: u64,
    weapon: &WeaponType,
    target: TargetKind,
    origin: (u16, u16),
    aim: (u16, u16),
    now: u32,
    roll: u32,
    damage: &mut i32,
) {
    let gun = weapon.tactical.expect("admitted tactical weapon");
    let suppressed = entities
        .get(shooter)
        .and_then(|e| e.infantry)
        .is_some_and(|man| man.tactical.suppressed(now));
    let covered = match target {
        TargetKind::Entity(id) => entities
            .get(id)
            .is_some_and(|e| e.is_deployed() || e.infantry.is_some_and(|s| s.is_prone())),
        _ => false,
    };
    let dx = u64::from(origin.0.abs_diff(aim.0));
    let dy = u64::from(origin.1.abs_diff(aim.1));
    let distance = ((dx * dx + dy * dy) * 256 * 256).isqrt() as u32;
    if roll
        >= accuracy(
            gun,
            distance,
            weapon.range_leptons.max(1) as u32,
            covered,
            suppressed,
        )
    {
        *damage = 0;
    }
}

pub(super) fn commit(
    entities: &mut EntityStore,
    shooter: u64,
    weapon: &WeaponType,
    target: TargetKind,
    now: u32,
) -> u32 {
    let gun = weapon.tactical.expect("admitted tactical weapon");
    let state = &mut entities
        .get_mut(shooter)
        .unwrap()
        .infantry
        .as_mut()
        .unwrap()
        .tactical;
    let delay = state.fired(now, gun, weapon.burst, weapon.rof);
    if let TargetKind::Entity(id) = target
        && let Some(enemy) = entities.get_mut(id)
    {
        if let Some(man) = enemy.infantry.as_mut() {
            man.tactical.under_fire(now, gun.suppression);
        } else if !enemy.passenger_role().occupants().ids().is_empty() {
            let occupants = enemy.passenger_role().occupants().ids().to_vec();
            for occupant in occupants {
                if let Some(man) = entities.get_mut(occupant).and_then(|e| e.infantry.as_mut()) {
                    man.tactical.under_fire(now, gun.suppression);
                }
            }
        }
    }
    delay
}

#[cfg(all(test, tests_sim_combat_d_z))]
#[test]
fn tactical_accuracy_interpolates_and_penalties_saturate() {
    let gun = TacticalWeapon {
        near_accuracy: 80,
        far_accuracy: 40,
        cover_penalty: 15,
        suppressed_penalty: 30,
        magazine: 30,
        carried: 120,
        reload: 90,
        resupply: 180,
        suppression: 30,
        burst_gap: 3,
    };
    assert_eq!(accuracy(gun, 0, 8, false, false), 80);
    assert_eq!(accuracy(gun, 4, 8, true, false), 45);
    assert_eq!(accuracy(gun, 8, 8, false, true), 10);
    assert_eq!(accuracy(gun, 10, 8, true, true), 0);
}
