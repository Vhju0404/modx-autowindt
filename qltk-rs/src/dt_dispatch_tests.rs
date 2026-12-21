use super::*;
use crate::dt_model::GearPiece;

#[test]
fn batch_prioritizes_gear_holder_and_enforces_proxy_exclusivity() {
    let mut batch = WinDtBatch { enabled: true, ..Default::default() };
    let mut global = DtGlobalConfig::default();
    global.values.insert("windt.threads".into(), "1".into());

    let mut a1 = DtAccount { id: "acc1".into(), user: "u1".into(), proxy: "1.2.3.4:8080".into(), ..Default::default() };
    a1.opts.insert("windt.f.nogd".into(), "1".into());
    let mut a2 = DtAccount { id: "acc2".into(), user: "u2".into(), proxy: "1.2.3.4:8080".into(), ..Default::default() };
    a2.opts.insert("windt.f.nogd".into(), "0".into());

    let packs = vec![GearPack { id: 1, holder_id: "acc2".into(), ..Default::default() }];
    let views = vec![
        AccLiveView { id: "acc1".into(), role: "main".into(), proxy_key: "1.2.3.4:8080:".into(), nogd: true, checked: true, ..Default::default() },
        AccLiveView { id: "acc2".into(), role: "main".into(), proxy_key: "1.2.3.4:8080:".into(), nogd: false, checked: true, ..Default::default() },
    ];
    let mut out = DispatchTickOut::default();
    let mut gp = GearPlan::default();
    batch.tick(100_000, &global, &[a1, a2], &packs, &mut gp, &views, &mut out);
    assert_eq!(out.launch_ids, vec!["acc2".to_string()], "Gear holder acc2 must run before acc1");
}

#[test]
fn camp_dispatch_pairs_linked_helper_and_appends_open_flag() {
    let mut camp = CampDispatch::default();
    let views = vec![
        AccLiveView {
            id: "acc1".into(), role: "main".into(), server: 21, partner_id: "acc2".into(),
            running: true, in_game: true, char_id: 101, char_name: "Main".into(), clan_id: 7,
            dt_need: "comp".into(), dt_spot: "27|3".into(), dt_sub_open: "1".into(), max_runs: 3,
            ..Default::default()
        },
        AccLiveView {
            id: "acc2".into(), role: "sub".into(), server: 21, partner_id: "acc1".into(),
            running: true, in_game: true, char_id: 202, char_name: "Sub".into(), clan_id: 7,
            dt_spot: "27|3".into(), dt_ready: true, checked: true,
            ..Default::default()
        },
    ];
    let mut out = DispatchTickOut::default();
    camp.tick(10_000, &views, &mut out);
    assert_eq!(out.directives["acc1"].camp_peer, "202|Sub|0");
    assert_eq!(out.directives["acc2"].camp_go, "3|101|Main|open");
}

#[test]
fn camp_dispatch_propagates_nogem_when_unlinked_sub_fails_so_main_stops_cleanly() {
    let mut camp = CampDispatch::default();
    let views = vec![
        AccLiveView {
            id: "acc9".into(), role: "main".into(), server: 21, partner_id: String::new(),
            running: true, in_game: true, char_id: 109, char_name: "Main9".into(), clan_id: 42,
            dt_need: "comp".into(), dt_spot: "27|1".into(), dt_sub_open: "1".into(), max_runs: 3,
            ..Default::default()
        },
        AccLiveView {
            id: "acc10".into(), role: "sub".into(), server: 21, partner_id: String::new(),
            running: true, in_game: true, char_id: 210, char_name: "Sub10".into(), clan_id: 42,
            dt_spot: "27|1".into(), dt_open: "nogem|0|5".into(), dt_ready: true, checked: true,
            ..Default::default()
        },
    ];
    let mut out = DispatchTickOut::default();
    camp.tick(10_000, &views, &mut out);
    assert_eq!(out.directives["acc9"].camp_peer, "0");
    assert_eq!(out.directives["acc9"].camp_peer_st, "nogem|0|5");
}

#[test]
fn gear_holder_stays_held_hands_off_on_same_tick_and_batch_never_double_launches() {
    let mut gear = GearPlan::default();
    let mut batch = WinDtBatch { enabled: true, ..Default::default() };
    let mut global = DtGlobalConfig::default();
    global.values.insert("windt.threads".into(), "2".into());

    let mut packs = vec![GearPack {
        id: 4,
        name: "Gói #4".into(),
        holder_id: "acc1".into(),
        server: "Vũ trụ 6".into(),
        gender: 2,
        items: vec![GearPiece { tpl: 555, sig: "abc".into(), gender: 2, ..Default::default() }],
        state: String::new(),
    }];
    let accs = vec![
        DtAccount { id: "acc1".into(), user: "u1".into(), server: 5, checked: true, ..Default::default() },
        DtAccount { id: "acc2".into(), user: "u2".into(), server: 5, checked: true, ..Default::default() },
        DtAccount { id: "acc3".into(), user: "u3".into(), server: 5, checked: true, ..Default::default() },
    ];

    // 1) While holder acc1 is still running & NOT day_done yet, gear_hold MUST already be true
    //    because acc2/acc3 are waiting for Gói #4 -> prevents acc1 from self-exiting on day_done!
    let mut views = vec![
        AccLiveView {
            id: "acc1".into(), role: "main".into(), server: 5, server_name: "Vũ trụ 6".into(),
            gender: 2, checked: true, running: true, in_game: true, char_id: 1001, char_name: "H1".into(),
            gear_body: "0,555,abc,2,0,0,0,0,Ao".into(), ..Default::default()
        },
        AccLiveView {
            id: "acc2".into(), role: "main".into(), server: 5, server_name: "Vũ trụ 6".into(),
            gender: 2, checked: true, running: false, in_game: false, ..Default::default()
        },
        AccLiveView {
            id: "acc3".into(), role: "main".into(), server: 5, server_name: "Vũ trụ 6".into(),
            gender: 2, checked: true, running: false, in_game: false, ..Default::default()
        },
    ];
    let mut out = DispatchTickOut::default();
    gear.tick(10_000, &mut packs, &views, &mut out);
    assert!(
        out.directives.get("acc1").map(|d| d.gear_hold).unwrap_or(false),
        "Active gear holder MUST have gear_hold=true proactively while next recipients wait!"
    );

    // 2) The exact tick acc1 becomes day_done=true ("Hôm nay đã tham gia doanh trại"):
    //    GearPlan MUST emit gear_give/gear_hold + launch acc2 on the SAME tick, AND WinDtBatch
    //    MUST NOT double-launch acc2 or open acc3 without a gear pack!
    views[0].day_done = true;
    let mut out2 = DispatchTickOut::default();
    gear.tick(11_000, &mut packs, &views, &mut out2);
    batch.tick(11_000, &global, &accs, &packs, &mut gear, &views, &mut out2);
    assert!(
        out2.directives.get("acc1").map(|d| d.gear_hold && !d.gear_give.is_empty()).unwrap_or(false),
        "Holder acc1 must receive gear_hold + gear_give on the exact tick day_done flips true!"
    );
    assert_eq!(
        out2.launch_ids,
        vec!["acc2".to_string()],
        "Must launch ONLY acc2 ONCE (zero duplicate launches and zero launching acc3 without gear)!"
    );

    // 3) Once acc2 confirms gear_done="1|1|...", ownership moves to acc2 AND old day_done holder acc1 is stopped!
    views[1].running = true;
    views[1].in_game = true;
    views[1].char_id = 2002;
    views[1].gear_done = "1|1|Nhận & mặc gói đồ xong".into();
    let mut out3 = DispatchTickOut::default();
    gear.tick(20_000, &mut packs, &views, &mut out3);
    assert_eq!(packs[0].holder_id, "acc2");
    assert!(
        out3.stop_ids.contains(&"acc1".to_string()),
        "Old day_done holder acc1 must stop cleanly right after handing off Gói #4!"
    );
}

#[test]
fn gear_plan_aborts_gender_mismatch_before_trading_and_never_steals_before_bag_sync() {
    let mut gear = GearPlan::default();
    let mut packs = vec![GearPack {
        id: 4,
        name: "Gói #4".into(),
        holder_id: "acc1".into(),
        server: "Vũ trụ 6".into(),
        gender: 2,
        items: vec![GearPiece { tpl: 555, sig: "abc".into(), gender: 2, ..Default::default() }],
        state: String::new(),
    }];
    // acc1 just logged in (`in_game=true`) but gear_body/gear_bag are still empty -> MUST NOT lose ownership!
    let mut views = vec![
        AccLiveView {
            id: "acc1".into(), role: "main".into(), server: 5, server_name: "Vũ trụ 6".into(),
            gender: 2, checked: true, running: true, in_game: true, day_done: true, char_id: 1001,
            ..Default::default()
        },
        AccLiveView {
            id: "acc2".into(), role: "main".into(), server: 5, server_name: "Vũ trụ 6".into(),
            gender: -1, checked: true, running: false, in_game: false,
            ..Default::default()
        },
    ];
    let mut out = DispatchTickOut::default();
    gear.tick(10_000, &mut packs, &views, &mut out);
    assert_eq!(packs[0].holder_id, "acc1", "Must never lose holder_id before gear_body/bag syncs");
    assert!(gear.moves.contains_key(&4));

    // Now acc2 logs in and turns out to be Namek (gender=1 != pack.gender=2) -> MUST abort move!
    views[1].running = true;
    views[1].in_game = true;
    views[1].gender = 1;
    let mut out2 = DispatchTickOut::default();
    gear.tick(12_000, &mut packs, &views, &mut out2);
    assert!(
        !gear.moves.contains_key(&4),
        "Must abort GearMove immediately when recipient logs in with mismatched gender!"
    );
}

#[test]
fn batch_wakes_offline_holder_outside_slice_in_give_only_mode() {
    let mut gear = GearPlan::default();
    let mut batch = WinDtBatch { enabled: true, ..Default::default() };
    let mut global = DtGlobalConfig::default();
    global.values.insert("windt.threads".into(), "2".into());
    global.values.insert("windt.from".into(), "2".into()); // Slice starts at acc2 (acc1 is outside slice!)
    global.values.insert("windt.to".into(), "3".into());

    let mut packs = vec![GearPack {
        id: 4,
        name: "Gói #4".into(),
        holder_id: "acc1".into(),
        server: "Vũ trụ 6".into(),
        gender: 2,
        items: vec![GearPiece { tpl: 555, sig: "abc".into(), gender: 2, ..Default::default() }],
        state: String::new(),
    }];
    let accs = vec![
        DtAccount { id: "acc1".into(), user: "u1".into(), server: 5, checked: true, ..Default::default() },
        DtAccount { id: "acc2".into(), user: "u2".into(), server: 5, checked: true, ..Default::default() },
        DtAccount { id: "acc3".into(), user: "u3".into(), server: 5, checked: true, ..Default::default() },
    ];
    let views = vec![
        AccLiveView {
            id: "acc1".into(), role: "main".into(), server: 5, server_name: "Vũ trụ 6".into(),
            gender: 2, checked: true, running: false, day_done: false, ..Default::default()
        },
        AccLiveView {
            id: "acc2".into(), role: "main".into(), server: 5, server_name: "Vũ trụ 6".into(),
            gender: 2, checked: true, running: false, day_done: false, ..Default::default()
        },
        AccLiveView {
            id: "acc3".into(), role: "main".into(), server: 5, server_name: "Vũ trụ 6".into(),
            gender: 2, checked: true, running: false, day_done: false, ..Default::default()
        },
    ];
    let mut out1 = DispatchTickOut::default();
    batch.tick(10_000, &global, &accs, &packs, &mut gear, &views, &mut out1);
    assert!(gear.wanted.contains_key("acc2"), "Batch must mark first waiter acc2 as wanted");

    let mut out2 = DispatchTickOut::default();
    gear.tick(11_000, &mut packs, &views, &mut out2);
    assert!(gear.moves.get(&4).map(|m| m.give_only && m.from_id == "acc1" && m.to_id == "acc2").unwrap_or(false));
    assert!(out2.launch_ids.contains(&"acc1".to_string()) && out2.launch_ids.contains(&"acc2".to_string()));
}
