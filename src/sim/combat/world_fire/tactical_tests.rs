use crate::rules::ruleset::RuleSet;
use crate::sim::combat::TargetKind;
use crate::sim::world::Simulation;

fn arena(accuracy: i32) -> (Simulation, RuleSet, u64, u64) {
    configured_arena(accuracy, "")
}

fn configured_arena(accuracy: i32, options: &str) -> (Simulation, RuleSet, u64, u64) {
    let ini = crate::sim::arena_fixture::clear_ground_ini(&format!(
        "[Warheads]\n0=AP\n[AP]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
         [Projectiles]\n0=P\n[P]\nInviso=yes\n[Weapons]\n0=Gun\n1=Stock\n2=Far\n\
         [Stock]\nDamage=30\nROF=15\nRange=8\nProjectile=P\nWarhead=AP\nSpeed=100\n\
         [Gun]\nDamage=30\nROF=15\nRange=8\nProjectile=P\nWarhead=AP\nSpeed=100\n\
         Tactical.Magazine=2\nTactical.Carried=4\nTactical.ReloadFrames=45\nTactical.ResupplyFrames=120\n\
         Tactical.SuppressionFrames=30\nTactical.SuppressedPenalty=100\n\
         Tactical.NearAccuracy={accuracy}\nTactical.FarAccuracy={accuracy}\n\
         [BuildingTypes]\n0=House\n[House]\n{options}\nStrength=500\nCanBeOccupied=yes\nCanOccupyFire=yes\nMaxNumberOccupants=3\n[InfantryTypes]\n0=Soldier\n1=Long\n[Long]\nStrength=100\nPrimary=Far\nOccupyWeapon=Far\n[Far]\nDamage=40\nRange=12\nProjectile=P\nWarhead=AP\nROF=15\n[Soldier]\nSight=7\nStrength=125\nArmor=none\nSpeed=4\nPrimary=Gun\nSecondary=Stock\nOccupyWeapon=Gun\n\
         SpeedType=Foot\nMovementZone=Infantry\nLocomotor={{4A582744-9839-11d1-B709-00A024DDAFD1}}\n"
    ));
    let rules = RuleSet::from_ini(&ini).unwrap();
    let mut sim = crate::sim::arena_fixture::rival_arena(&rules, 0xC5);
    crate::sim::world::intern_rule_type_ids(&mut sim.interner, &rules);
    sim.resolve_type_handles(&rules);
    let a = sim
        .spawn_object("Soldier", "Americans", 8, 9, 0, &rules)
        .unwrap();
    let b = sim
        .spawn_object("Soldier", "Russians", 8, 13, 0, &rules)
        .unwrap();
    (sim, rules, a, b)
}

fn shoot(
    sim: &mut Simulation,
    rules: &RuleSet,
    shooter: u64,
    target: u64,
    frame: u32,
    use_prepared: bool,
) -> Option<i32> {
    let snap = super::super::build_attacker_snapshot(
        sim.substrate.entities.get(shooter).unwrap(),
        sim.substrate.entities.body_facing(shooter).unwrap(),
        sim.substrate.entities.mission(shooter).unwrap(),
        TargetKind::Entity(target),
        None,
    );
    let obj = rules.object("Soldier").unwrap();
    let selected = super::super::combat_weapon::SelectedWeapon {
        weapon_id: "Gun",
        weapon: rules.weapon("Gun").unwrap(),
        warhead: rules.warhead("AP").unwrap(),
        slot: super::super::combat_weapon::WeaponSlot::Primary,
        index: 0,
        air_garrison: None,
    };
    let target_entity = sim.substrate.entities.get(target).unwrap();
    let target_coords = (
        target_entity.position.rx(),
        target_entity.position.ry(),
        target_entity.position.sub_x(),
        target_entity.position.sub_y(),
    );
    let target_type_ref = target_entity.type_ref();
    let prepared = use_prepared.then(|| {
        let slot = sim.substrate.entities.slot_of(shooter).unwrap();
        let firer = sim.substrate.entities.get(shooter).unwrap();
        let mission = sim.substrate.entities.mission(shooter).unwrap();
        let target_status = sim
            .substrate
            .entities
            .status(target)
            .expect("target status");
        let prep = super::try_prepare_shot(
            &sim.substrate.entities,
            &sim.substrate.voxel_anims,
            &sim.interner,
            &sim.terrain_objects,
            &sim.session,
            &sim.houses,
            sim.map.resolved_terrain.as_ref(),
            &sim.map.shared_cell_dummy,
            rules,
            slot,
            firer,
            obj,
            mission,
            TargetKind::Entity(target),
            target_coords,
            target_status,
            &selected,
        )
        .expect("try_prepare_shot must produce a PreparedShot");
        Box::new(prep)
    });
    let mut out = super::super::CombatEmit::default();
    let mut effects = crate::sim::world::FrameEffects::empty();

    let bullet_id = super::emit_admitted_fire(
        sim,
        rules,
        super::AdmittedFire {
            prepared,
            snap,
            obj,
            selected,
            target_coords,
            target_type_ref,
            is_garrison: false,
        },
        frame,
        &mut out,
        None,
        &mut effects,
    )?;
    Some(
        sim.projectiles()
            .get(bullet_id)
            .expect("launched bullet in store")
            .payload()
            .base_damage,
    )
}

#[test]
fn tactical_live_fire_counts_only_launches_and_requires_quiet_after_exhaustion() {
    for prepared in [false, true] {
        let (mut sim, rules, a, b) = arena(100);
        assert!(rules.weapon("Stock").unwrap().tactical.is_none());
        for (frame, expected) in [
            (0, Some(30)),
            (14, None),
            (15, Some(30)),
            (59, None),
            (60, Some(30)),
            (75, Some(30)),
            (194, None),
        ] {
            assert_eq!(
                shoot(&mut sim, &rules, a, b, frame, prepared),
                expected,
                "frame {frame}"
            );
        }
        assert_eq!(shoot(&mut sim, &rules, b, a, 194, prepared), Some(30));
        assert_eq!(shoot(&mut sim, &rules, a, b, 195, prepared), None);
        assert_eq!(shoot(&mut sim, &rules, a, b, 313, prepared), None);
        assert_eq!(shoot(&mut sim, &rules, a, b, 314, prepared), Some(30));
        assert_eq!(shoot(&mut sim, &rules, b, a, 315, prepared), Some(0));
        assert_eq!(shoot(&mut sim, &rules, b, a, 360, prepared), Some(30));
    }
}

#[test]
fn tactical_misses_consume_rounds_and_suppress_across_frame_wrap() {
    let (mut sim, rules, a, b) = arena(0);
    assert_eq!(shoot(&mut sim, &rules, a, b, u32::MAX - 10, false), Some(0));
    assert_eq!(shoot(&mut sim, &rules, a, b, 3, false), None);
    assert_eq!(shoot(&mut sim, &rules, a, b, 4, false), Some(0));
    let target = sim
        .substrate
        .entities
        .get(b)
        .unwrap()
        .infantry
        .unwrap()
        .tactical;
    assert!(target.suppressed(33));
    assert!(!target.suppressed(34));
}

#[test]
fn tactical_garrison_misses_suppress_without_chipping_health_and_hits_do_not_double_count() {
    let _ares = crate::rules::ares_switch::read_ares_way(true);
    for (accuracy, pass, man_hp, house_hp) in
        [(0, 100, 125, 500), (100, 100, 95, 500), (100, 0, 125, 470)]
    {
        let (mut sim, rules, shooter, man) = configured_arena(
            accuracy,
            &format!("Tactical.Garrison=yes\nUC.PassThrough={pass}%\nUC.DamageMultiplier=100%"),
        );
        let house = sim
            .spawn_object("House", "Russians", 8, 11, 0, &rules)
            .unwrap();
        sim.techno_limbo_with_context(man, crate::sim::world::UninitContext::new(&rules));
        sim.substrate.attach_garrison_occupant(house, man).unwrap();
        assert!(sim.apply_command(
            "Americans",
            &crate::sim::command::Command::Attack {
                attacker_id: shooter,
                target_id: house
            },
            Some(&rules),
        ));
        crate::sim::arena_fixture::discover(&mut sim, house);
        crate::sim::arena_fixture::own(&mut sim, shooter);
        crate::sim::combat::garrison_orders::observe(&mut sim, house, &rules, None);
        let grid = sim.path_grid_snapshot().unwrap();
        for _ in 0..8 {
            sim.advance_tick(&[], Some(&rules), Some(&grid), None, 67);
        }
        let entities = sim.entities();
        assert!(
            entities
                .get(man)
                .unwrap()
                .infantry
                .unwrap()
                .tactical
                .suppressed(8)
        );
        assert_eq!(
            entities.health(man).unwrap().current(),
            man_hp,
            "accuracy={accuracy} pass={pass}"
        );
        assert_eq!(
            entities.health(house).unwrap().current(),
            house_hp,
            "accuracy={accuracy} pass={pass}"
        );
    }
}

#[test]
fn tactical_burst_reload_and_supply_survive_serialization() {
    use vera20k_sim_world::sim::infantry_state::InfantryRuntime;
    let (_, rules, _, _) = arena(100);
    let mut gun = rules.weapon("Gun").unwrap().tactical.unwrap();
    gun.magazine = 6;
    gun.carried = 9;
    gun.burst_gap = 3;
    let mut man = InfantryRuntime::new();
    for (now, wait) in [
        (0, 3),
        (3, 3),
        (6, 18),
        (24, 3),
        (27, 3),
        (30, 45),
        (75, 3),
        (78, 3),
        (81, 120),
    ] {
        assert!(man.tactical.ready(now));
        assert_eq!(man.tactical.fired(now, gun, 3, 18), wait);
        man.tactical.under_fire(now + 1, 0);
        let saved = serde_json::to_string(&man).unwrap();
        man = serde_json::from_str(&saved).unwrap();
        assert!(!man.tactical.ready(now + wait - 1));
    }
    assert!(!man.tactical.ready(201));
    man.tactical.under_fire(202, 30);
    assert!(man.tactical.ready(202));
    assert_eq!(man.tactical.fired(202, gun, 3, 18), 3);
}

#[test]
fn tactical_garrison_rotates_past_reloading_soldier_and_receives_fire() {
    use crate::map::entities::EntityCategory;
    use crate::sim::game_entity::GameEntity;
    let (mut sim, rules, a, b) = arena(100);
    let c = sim
        .spawn_object("Soldier", "Americans", 9, 9, 0, &rules)
        .unwrap();
    let house = 500;
    let mut building = GameEntity::test_default_of_category(
        house,
        "House",
        "Americans",
        10,
        10,
        EntityCategory::Structure,
    );
    for man in [a, c] {
        building
            .passenger_role_mut_for_test()
            .occupants_mut()
            .add_for_test(man);
    }
    sim.substrate.entities.insert(building);
    let entities = &mut sim.substrate.entities;
    let snap = super::super::build_attacker_snapshot(
        entities.get(house).unwrap(),
        entities.body_facing(house).unwrap(),
        entities.mission(house).unwrap(),
        TargetKind::Entity(b),
        None,
    );
    let obj = rules.object("House").unwrap();
    let weapon = rules.weapon("Gun").unwrap();
    assert_eq!(
        super::tactical::ready_shooter(entities, &snap, obj, true, None, 0),
        Some(a)
    );
    super::tactical::commit(entities, a, weapon, TargetKind::Entity(b), 0);
    super::tactical::commit(entities, a, weapon, TargetKind::Entity(b), 15);
    assert_eq!(
        super::tactical::ready_shooter(entities, &snap, obj, true, None, 59),
        None
    );
    assert_eq!(
        super::tactical::ready_shooter(entities, &snap, obj, true, None, 59),
        Some(c)
    );
    super::tactical::commit(entities, b, weapon, TargetKind::Entity(house), 59);
    for id in [a, c] {
        let state = entities.get(id).unwrap().infantry.unwrap().tactical;
        assert!(state.ready(60));
        assert!(state.suppressed(60));
    }
}

#[test]
fn tactical_ammunition_and_rule_changes_affect_sync() {
    let (mut sim, rules, a, b) = arena(100);
    let (_, other, _, _) = arena(99);
    assert_ne!(
        rules.simulation_config_hash(),
        other.simulation_config_hash()
    );
    let before = sim.state_hash();
    super::tactical::commit(
        &mut sim.substrate.entities,
        a,
        rules.weapon("Gun").unwrap(),
        TargetKind::Entity(b),
        1,
    );
    assert_ne!(before, sim.state_hash());
}

#[test]
fn tactical_garrison_range_is_opt_in_and_uses_the_actual_weapon() {
    use crate::sim::combat::in_range::{MaplessTarget, mapless_in_range};
    for (options, allowed) in [
        ("", false),
        ("Tactical.Garrison=yes", true),
        ("Tactical.Garrison=yes\nTactical.FireLimit=4", false),
    ] {
        let (mut sim, rules, man, _) = configured_arena(100, options);
        let id = sim
            .spawn_object("House", "Americans", 10, 10, 0, &rules)
            .unwrap();
        sim.substrate
            .entities
            .get_mut(id)
            .unwrap()
            .passenger_role_mut()
            .occupants_mut()
            .add_for_test(man);
        let entities = &sim.substrate.entities;
        let house = entities.get(id).unwrap();
        let center = crate::sim::movement::ground_pose::object_get_coords(house, false, None);
        let reaches = |cells: i32| {
            mapless_in_range(
                house,
                MaplessTarget::Point(crate::sim::sim_geo::DriveCoord {
                    x: center.x + cells * 256,
                    ..center
                }),
                rules.weapon("Gun").unwrap(),
                &rules,
                &sim.interner,
                Some(entities),
            )
        };
        assert!(reaches(4));
        assert_eq!(reaches(8), allowed, "{options}");
        assert!(!reaches(9));
    }
}

#[test]
fn tactical_garrison_quiet_duration_wrap_and_whole_building_release() {
    use crate::sim::passenger::GarrisonOrders;
    for reaction in [0, 1, 2] {
        for event in [0, 2] {
            let mut o = GarrisonOrders {
                limit: Some(3),
                reaction: Some(reaction),
                permanent: true,
                ..Default::default()
            };
            o.react(0, event, 10);
            assert_eq!(o.quiet(10), reaction != event);
            assert_eq!(o.limit, Some(if reaction == event { u8::MAX } else { 3 }));
            assert_eq!(o.spotted, event == 2);
        }
    }
    let mut o = GarrisonOrders {
        limit: Some(3),
        until: Some(4),
        ..Default::default()
    };
    assert_eq!(o.seconds_left(u32::MAX), 1);
    assert!(!o.quiet(4));
    o.react(0, 0, 4);
    assert_eq!(o.limit, Some(3));
}
#[test]
fn tactical_garrison_enemy_detection_shared_and_cleared_on_exit() {
    use crate::sim::combat::garrison_orders::{hidden, observe};
    let (mut sim, rules, man, _) =
        configured_arena(100, "Tactical.Garrison=yes\nTactical.DetectionCells=3");
    let id = sim
        .spawn_object("House", "Americans", 10, 9, 0, &rules)
        .unwrap();
    let obj = rules.object("House").unwrap();
    let team = sim
        .substrate
        .entities
        .get_mut(id)
        .unwrap()
        .passenger_role_mut()
        .occupants_mut();
    team.add_for_test(man);
    team.orders.permanent = true;
    team.orders.reaction = Some(2);
    observe(&mut sim, id, &rules, None);
    assert!(hidden(sim.entities().get(id).unwrap(), obj));
    sim.spawn_object("Soldier", "Russians", 10, 11, 0, &rules)
        .unwrap();
    observe(&mut sim, id, &rules, None);
    assert!(!hidden(sim.entities().get(id).unwrap(), obj));
    let team = sim
        .substrate
        .entities
        .get_mut(id)
        .unwrap()
        .passenger_role_mut()
        .occupants_mut();
    assert!(!team.orders.quiet(0));
    team.remove_expired(man);
    assert_eq!(team.orders, Default::default());
}

#[test]
fn tactical_garrison_mixed_crew_orders_and_witness() {
    use crate::sim::{combat::garrison_orders::*, command::GarrisonOrder::*};
    let (mut sim, rules, man, _) =
        configured_arena(100, "Tactical.Garrison=yes\nTactical.DetectionCells=3");
    let id = sim
        .spawn_object("House", "Americans", 10, 9, 0, &rules)
        .unwrap();
    let mg = sim
        .spawn_object("Long", "Americans", 10, 7, 0, &rules)
        .unwrap();
    let far = sim
        .spawn_object("Soldier", "Russians", 10, 19, 0, &rules)
        .unwrap();
    assert!(post(&sim, &rules, id).is_none());
    sim.session
        .set_current_house_for_test(Some(sim.interner.intern("Americans")));
    let team = sim
        .substrate
        .entities
        .get_mut(id)
        .unwrap()
        .passenger_role_mut()
        .occupants_mut();
    team.add_for_test(man);
    team.add_for_test(mg);
    let get = |s: &Simulation| post(s, &rules, id).unwrap();
    let info = get(&sim);
    assert_eq!((info.shortest, info.maximum, info.limit), (8, 12, 12));
    let gun = firing_port(
        sim.entities().get(id).unwrap(),
        sim.entities().get(far).unwrap(),
        sim.entities(),
        &rules,
        &sim.interner,
        0,
    )
    .unwrap();
    assert_eq!(gun.air_garrison.unwrap().fire_index, 1);
    let order = |s: &mut Simulation, o| issue(s, &rules, id, o);
    order(&mut sim, Range(4));
    order(&mut sim, QuietSeconds(30));
    order(&mut sim, Range(13));
    order(&mut sim, Reaction(1));
    assert_eq!((get(&sim).limit, get(&sim).remaining), (4, 30));
    order(&mut sim, Resume);
    assert_eq!((get(&sim).limit, get(&sim).remaining), (4, 0));
    order(&mut sim, Permanent);
    observe(&mut sim, id, &rules, Some(man));
    assert!(get(&sim).orders.spotted && get(&sim).orders.permanent);
    order(&mut sim, Reaction(2));
    assert_eq!(get(&sim).limit, 12);
    assert!(!get(&sim).orders.permanent);
    order(&mut sim, Reset);
    assert_eq!(get(&sim).reaction, 0);
    assert!(get(&sim).orders.spotted);
    sim.session
        .set_current_house_for_test(Some(sim.interner.intern("Russians")));
    assert!(post(&sim, &rules, id).is_none());
}

#[test]
fn tactical_garrison_crossfire_requires_discovery_and_a_live_launch() {
    use crate::sim::combat::garrison_orders::hidden;
    let (mut sim, rules, man, enemy) =
        configured_arena(100, "Tactical.Garrison=yes\nTactical.DetectionCells=3");
    let id = sim
        .spawn_object("House", "Americans", 10, 9, 0, &rules)
        .unwrap();
    let team = sim
        .substrate
        .entities
        .get_mut(id)
        .unwrap()
        .passenger_role_mut()
        .occupants_mut();
    team.add_for_test(man);
    team.orders.permanent = true;
    let launch = |sim: &mut Simulation, from, to| {
        let (_, mut hot) = sim.substrate.entities.hot_slot_mut_for_test(from).unwrap();
        hot.attack_target_mut()
            .set_for_test(Some(TargetKind::Entity(to)));
        let entities = sim.entities();
        let snap = if from == id {
            super::shot_phases::visit_snapshot(
                entities,
                &sim.interner,
                &rules,
                &super::FireVisit::Building {
                    id,
                    shot: super::super::BuildingShot::Mission {
                        weapon: 0,
                        target: TargetKind::Entity(to),
                    },
                },
            )
            .unwrap()
        } else {
            super::shot_phases::visit_snapshot(
                entities,
                &sim.interner,
                &rules,
                &super::FireVisit::InfantryTarget(from),
            )
            .unwrap()
        };
        let mut out = super::super::CombatEmit::default();
        let mut effects = crate::sim::world::FrameEffects::empty();
        let shot = super::admit_attacker_fire(
            sim,
            &rules,
            &snap,
            false,
            0,
            false,
            &mut super::FireReach::default(),
            &mut out,
            &mut effects,
        )?;
        super::emit_admitted_fire(sim, &rules, shot, 0, &mut out, None, &mut effects)
    };
    assert!(launch(&mut sim, id, enemy).is_none(), "silent post");
    assert!(
        launch(&mut sim, enemy, id).is_none(),
        "undiscovered garrison"
    );
    let o = &mut sim
        .substrate
        .entities
        .get_mut(id)
        .unwrap()
        .passenger_role_mut()
        .occupants_mut()
        .orders;
    o.permanent = false;
    o.limit = Some(2);
    assert!(launch(&mut sim, id, enemy).is_none(), "outside fire limit");
    assert!(hidden(
        sim.entities().get(id).unwrap(),
        rules.object("House").unwrap()
    ));
    sim.substrate
        .entities
        .get_mut(id)
        .unwrap()
        .passenger_role_mut()
        .occupants_mut()
        .orders
        .limit = None;
    assert!(launch(&mut sim, id, enemy).is_some(), "post must launch");
    assert!(!hidden(
        sim.entities().get(id).unwrap(),
        rules.object("House").unwrap()
    ));
    assert!(
        launch(&mut sim, enemy, id).is_some(),
        "opponent can now shoot"
    );
}
