fn ring_far_seats(game: &mut Game<'_>) {
    let Some(host) = game.lan.as_ref() else {
        return;
    };
    if host.far.is_none() {
        return;
    }
    let ring = mod_ringworld::generator::ring_circumference();
    let hub = &host.hub;
    let players: Vec<_> = hub
        .guests
        .iter()
        .filter_map(|g| {
            let seat = g.sender.far_seat()?;
            let protected = hub.terrain_protected(g.conn, &g.dimension);
            let dim = Dim::from_name(g.dimension);
            let mut position = g.position;
            // The client asks for land around where it counts itself, maybe laps from where the server does.
            if let Some(c) = ring.filter(|_| dim == Dim::Overworld) {
                position[0] = mod_ringworld::ring::view::client_x(g.uuid, position[0], c);
            }
            Some((seat, position, dim, protected))
        })
        .collect();
    for (seat, position, dim, protected) in players {
        let source = if protected { None } else { game.lod_source_in(dim) };
        let save = if protected { None } else { game.save_in(dim) };
        seat.settle(position, dim.id(), source, save);
    }
}
