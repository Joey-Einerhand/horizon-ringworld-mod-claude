fn ring_near_reach(render: i32) -> i32 {
    mod_ringworld::generator::near_reach().map_or(render, |reach| render.min(reach))
}
