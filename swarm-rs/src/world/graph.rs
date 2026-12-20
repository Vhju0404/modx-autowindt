use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EdgeKind {
    Portal,
    NpcMenu,
    DropCoord,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PortalSide {
    Auto,
    Left,
    Right,
    Center,
}

#[derive(Clone, Debug)]
pub struct RouteEdge {
    pub from_map: u16,
    pub to_map: u16,
    pub kind: EdgeKind,
    pub cost: i32,
    pub side: PortalSide,
    pub npc_id: i16,
    pub menu_hints: &'static [&'static str],
    pub fallback_idx: i8,
    pub target_x: i16,
    pub target_y: i16,
    pub required_planet: i8, // -1 = any
}

impl RouteEdge {
    fn portal(from: u16, to: u16, cost: i32, side: PortalSide) -> Self {
        Self {
            from_map: from,
            to_map: to,
            kind: EdgeKind::Portal,
            cost,
            side,
            npc_id: -1,
            menu_hints: &[],
            fallback_idx: -1,
            target_x: -1,
            target_y: -1,
            required_planet: -1,
        }
    }

    fn drop(from: u16, to: u16, tx: i16, ty: i16) -> Self {
        Self {
            from_map: from,
            to_map: to,
            kind: EdgeKind::DropCoord,
            cost: 12,
            side: PortalSide::Auto,
            npc_id: -1,
            menu_hints: &[],
            fallback_idx: -1,
            target_x: tx,
            target_y: ty,
            required_planet: -1,
        }
    }

    fn npc(
        from: u16,
        to: u16,
        npc_id: i16,
        hints: &'static [&'static str],
        fallback: i8,
        planet: i8,
    ) -> Self {
        Self {
            from_map: from,
            to_map: to,
            kind: EdgeKind::NpcMenu,
            cost: 25,
            side: PortalSide::Auto,
            npc_id,
            menu_hints: hints,
            fallback_idx: fallback,
            target_x: -1,
            target_y: -1,
            required_planet: planet,
        }
    }
}

pub struct MapGraph {
    adj: HashMap<u16, Vec<RouteEdge>>,
}

impl MapGraph {
    pub fn nro_default() -> Self {
        let mut g = Self { adj: HashMap::new() };
        // Trái Đất
        g.add_chain(&[42, 0, 1, 2, 3, 4, 5, 6], 10);
        g.add_chain(&[39, 21, 0], 8);
        g.add_chain(&[3, 27, 28, 29, 30], 10);
        g.add_bidir(5, 29, 10);
        g.add_bidir(2, 24, 10);
        g.add_bidir(1, 47, 12);
        g.add_bidir(47, 111, 12);
        g.add_edge(RouteEdge::portal(47, 46, 12, PortalSide::Center));
        g.add_edge(RouteEdge::portal(46, 45, 12, PortalSide::Center));
        g.add_edge(RouteEdge::drop(46, 47, 100, 576));
        g.add_edge(RouteEdge::drop(45, 46, 100, 576));
        g.add_edge(RouteEdge::npc(45, 48, 19, &["denkaio", "gotokaio"], 3, -1));
        g.add_edge(RouteEdge::npc(48, 45, 20, &["vethandien", "dichuyen", "palace"], 3, -1));
        g.add_edge(RouteEdge::npc(48, 50, 20, &["thanhdiakaio", "dichuyen"], 3, -1));
        g.add_edge(RouteEdge::npc(50, 48, 44, &["denkaio", "hanhtinhkaio", "kaio", "gotokaio"], 0, -1));
        g.add_edge(RouteEdge::npc(50, 154, 44, &["hanhtinhbill", "bill"], 1, -1));
        g.add_edge(RouteEdge::npc(154, 50, 55, &["thanhdiakaio", "vekaio", "kaio"], 0, -1));
        g.add_edge(RouteEdge::npc(154, 155, 44, &["nguctu", "hanhtinhnguctu"], 1, -1));
        g.add_edge(RouteEdge::npc(155, 154, 44, &["hanhtinhbill", "bill", "ve"], 0, -1));

        // Namếc
        g.add_chain(&[43, 7, 8, 9, 11, 12, 13, 10], 10);
        g.add_chain(&[40, 22, 7], 8);
        g.add_chain(&[11, 31, 32, 33, 34], 10);
        g.add_bidir(13, 33, 10);
        g.add_bidir(9, 25, 10);

        // Xayda
        g.add_chain(&[52, 44, 14, 15, 16, 17, 18, 20, 19], 10);
        g.add_chain(&[41, 23, 14], 8);
        g.add_chain(&[17, 35, 36, 37, 38], 10);
        g.add_bidir(20, 37, 10);
        g.add_bidir(16, 26, 10);

        // Liên hành tinh qua Trạm tàu vũ trụ (24/25/26) & Siêu thị (84)
        g.add_edge(RouteEdge::npc(24, 25, 10, &["namek", "namec"], 0, -1));
        g.add_edge(RouteEdge::npc(24, 26, 10, &["xayda"], 1, -1));
        g.add_edge(RouteEdge::npc(24, 84, 10, &["sieuthi"], 2, -1));
        g.add_edge(RouteEdge::npc(25, 24, 11, &["traidat"], 0, -1));
        g.add_edge(RouteEdge::npc(25, 26, 11, &["xayda"], 1, -1));
        g.add_edge(RouteEdge::npc(25, 84, 11, &["sieuthi"], 2, -1));
        g.add_edge(RouteEdge::npc(26, 24, 12, &["traidat"], 0, -1));
        g.add_edge(RouteEdge::npc(26, 25, 12, &["namek", "namec"], 1, -1));
        g.add_edge(RouteEdge::npc(26, 84, 12, &["sieuthi"], 2, -1));
        g.add_edge(RouteEdge::npc(84, 24, 10, &["traidat", "ve"], 0, 0));
        g.add_edge(RouteEdge::npc(84, 25, 10, &["namek", "namec", "ve"], 0, 1));
        g.add_edge(RouteEdge::npc(84, 26, 10, &["xayda", "ve"], 0, 2));

        // Nappa & Cold
        g.add_edge(RouteEdge::npc(19, 68, 12, &["nappa"], 1, -1));
        g.add_edge(RouteEdge::npc(68, 19, 12, &["vegeta", "xayda", "ve"], 0, -1));
        g.add_chain(&[68, 69, 70, 71, 72, 64, 65, 63, 66, 67, 73, 74, 75, 76, 77, 81, 82, 83, 79, 80], 10);
        g.add_edge(RouteEdge::npc(19, 109, 12, &["cold"], 0, -1));
        g.add_chain(&[109, 108, 107, 110, 106], 10);
        g.add_bidir(109, 105, 10);
        g.add_bidir(109, 106, 10);
        g.add_bidir(106, 107, 10);
        g.add_bidir(108, 105, 10);
        g.add_bidir(80, 105, 10);

        // Doanh Trại Độc Nhãn (10 phòng tuyến tính theo ModXmap.way)
        g.add_chain(&[53, 58, 59, 60, 61, 62, 55, 56, 54, 57], 10);

        // Các map đặc biệt / sự kiện có NPC thoát về đại lục (ModXmap.buildNpcLinks)
        g.add_edge(RouteEdge::npc(153, 5, 10, &["daokame", "kame"], 0, -1));
        g.add_edge(RouteEdge::npc(113, 52, 22, &["vedaihoivothuat", "daihoi", "ve"], 0, -1));
        g.add_edge(RouteEdge::npc(127, 52, 44, &["vedaihoivothuat", "daihoi", "ve"], 0, -1));
        g.add_edge(RouteEdge::npc(129, 52, 23, &["vedaihoivothuat", "daihoi", "ve"], 0, -1));
        g.add_edge(RouteEdge::npc(181, 52, 44, &["venha", "ve"], 0, -1));
        g.add_edge(RouteEdge::npc(102, 27, 38, &["rungbamboo", "quakhu", "ve"], 1, -1));
        g.add_edge(RouteEdge::npc(123, 0, 49, &["langaru", "ve"], 0, -1));
        g.add_edge(RouteEdge::npc(122, 0, 49, &["langaru", "ve"], 1, -1));
        g.add_edge(RouteEdge::npc(131, 80, 60, &["nuikhiden", "ve"], 1, -1));
        g.add_edge(RouteEdge::npc(139, 24, 63, &["traidat", "ve"], 0, -1));
        g.add_edge(RouteEdge::npc(126, 19, 53, &["ok", "ve"], 0, -1));
        g
    }

    fn add_edge(&mut self, e: RouteEdge) {
        self.adj.entry(e.from_map).or_default().push(e);
    }

    fn add_bidir(&mut self, a: u16, b: u16, cost: i32) {
        self.add_edge(RouteEdge::portal(a, b, cost, PortalSide::Right));
        self.add_edge(RouteEdge::portal(b, a, cost, PortalSide::Left));
    }

    fn add_chain(&mut self, maps: &[u16], cost: i32) {
        for pair in maps.windows(2) {
            self.add_bidir(pair[0], pair[1], cost);
        }
    }

    pub fn outgoing_count(&self, map_id: u16, planet: i8) -> usize {
        self.adj
            .get(&map_id)
            .map(|edges| {
                edges
                    .iter()
                    .filter(|e| e.required_planet < 0 || planet < 0 || e.required_planet == planet)
                    .count()
            })
            .unwrap_or(0)
    }

    pub fn find_path(
        &self,
        start: u16,
        goal: u16,
        planet: i8,
        penalties: &HashMap<(u16, u16), i64>,
        now_ms: i64,
    ) -> Option<Vec<RouteEdge>> {
        if start == goal {
            return Some(Vec::new());
        }
        let mut dist: HashMap<u16, i32> = HashMap::new();
        let mut prev: HashMap<u16, RouteEdge> = HashMap::new();
        let mut visited: HashSet<u16> = HashSet::new();
        let mut frontier: Vec<u16> = vec![start];
        dist.insert(start, 0);

        while !frontier.is_empty() {
            let mut best_i = 0;
            let mut best_d = dist[&frontier[0]];
            for (i, &n) in frontier.iter().enumerate().skip(1) {
                let d = dist[&n];
                if d < best_d {
                    best_d = d;
                    best_i = i;
                }
            }
            let u = frontier.swap_remove(best_i);
            if !visited.insert(u) {
                continue;
            }
            if u == goal {
                break;
            }
            if let Some(edges) = self.adj.get(&u) {
                for e in edges {
                    if e.required_planet >= 0 && planet >= 0 && e.required_planet != planet {
                        continue;
                    }
                    let mut step_cost = e.cost;
                    if let Some(&until) = penalties.get(&(e.from_map, e.to_map)) {
                        if until > now_ms {
                            step_cost += 500;
                        }
                    }
                    let nd = best_d + step_cost;
                    if dist.get(&e.to_map).map(|&cur| nd < cur).unwrap_or(true) {
                        dist.insert(e.to_map, nd);
                        prev.insert(e.to_map, e.clone());
                        if !visited.contains(&e.to_map) {
                            frontier.push(e.to_map);
                        }
                    }
                }
            }
        }

        if !prev.contains_key(&goal) {
            return None;
        }
        let mut path = Vec::new();
        let mut cur = goal;
        let mut guard = 0;
        while cur != start && guard < 128 {
            guard += 1;
            let e = prev.get(&cur)?.clone();
            cur = e.from_map;
            path.push(e);
        }
        if cur != start {
            return None;
        }
        path.reverse();
        Some(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dijkstra_routes_across_planets_and_avoids_penalized_edges() {
        let g = MapGraph::nro_default();
        let pen = HashMap::new();
        let p = g.find_path(22, 46, 1, &pen, 1000).unwrap();
        assert!(p.iter().any(|e| e.from_map == 25 && e.to_map == 24));
        assert_eq!(p.last().unwrap().to_map, 46);

        let mut pen2 = HashMap::new();
        pen2.insert((11, 31), 60_000);
        let p2 = g.find_path(11, 13, 1, &pen2, 1000).unwrap();
        assert_eq!(p2[0].to_map, 12);
        assert_eq!(p2[1].to_map, 13);
    }

    #[test]
    fn kaio_sacred_and_special_maps_can_route_back_to_villages_and_camp() {
        let g = MapGraph::nro_default();
        let pen = HashMap::new();
        // Thánh địa Kaio (50) -> Làng Kakarot (14) for Xayda
        let p50_14 = g.find_path(50, 14, 2, &pen, 1000).expect("50 -> 14");
        assert_eq!(p50_14[0].from_map, 50);
        assert_eq!(p50_14[0].to_map, 48);
        assert_eq!(p50_14[0].npc_id, 44);
        assert_eq!(p50_14[1].from_map, 48);
        assert_eq!(p50_14[1].to_map, 45);
        assert_eq!(p50_14.last().unwrap().to_map, 14);
        // Thánh địa Kaio (50) -> Rừng Bamboo (27)
        let p50_27 = g.find_path(50, 27, 2, &pen, 1000).expect("50 -> 27");
        assert_eq!(p50_27.last().unwrap().to_map, 27);
        // Hành tinh Bill (154) & Khu vực bang (153) -> Rừng Bamboo (27)
        assert!(g.find_path(154, 27, 0, &pen, 1000).is_some());
        assert!(g.find_path(153, 27, 1, &pen, 1000).is_some());
    }
}
