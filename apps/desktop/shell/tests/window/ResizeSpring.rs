use super::ResizeSpring;

#[test]
fn rest_to_target_is_monotonic_and_settles_at_both_refresh_rates() {
    for hz in [60, 120] {
        let mut spring = ResizeSpring {
            target: [200.0; 4],
            ..Default::default()
        };
        let mut previous = 0.0;
        for _ in 0..hz {
            spring.advance(1.0 / f64::from(hz));
            assert!((previous..=200.0).contains(&spring.values[0]));
            previous = spring.values[0];
        }
        assert_eq!(spring.values, [200.0; 4]);
        assert_eq!(spring.velocities, [0.0; 4]);
    }
}

#[test]
fn retarget_preserves_position_and_velocity_then_settles() {
    let mut spring = ResizeSpring {
        target: [200.0; 4],
        ..Default::default()
    };
    spring.advance(0.08);
    let values = spring.values;
    let velocity = spring.velocities;
    spring.target = [-50.0; 4];
    assert_eq!(spring.values, values);
    assert_eq!(spring.velocities, velocity);
    for _ in 0..120 {
        spring.advance(1.0 / 120.0);
    }
    assert_eq!(spring.values, [-50.0; 4]);
}

#[test]
fn physical_edges_never_reverse_during_expansion_or_contraction() {
    for hz in [60, 120] {
        for (from, to) in [
            (
                [480.0, 300.0, 1520.0, 1040.0],
                [280.0, 100.0, 1920.0, 1440.0]
            ),
            (
                [280.0, 100.0, 1920.0, 1440.0],
                [480.0, 300.0, 1520.0, 1040.0]
            )
        ] {
            let mut spring = ResizeSpring::default();
            spring.reset(from);
            spring.target = to;
            let mut previous = spring.edges().map(f64::round);
            let destination = [to[0], to[1], to[0] + to[2], to[1] + to[3]];
            let mut finished = false;
            for frame in 1..=hz {
                finished = spring.advance(1.0 / f64::from(hz));
                let edges = spring.edges().map(f64::round);
                for axis in 0..4 {
                    assert!(edges[axis] >= previous[axis].min(destination[axis]));
                    assert!(edges[axis] <= previous[axis].max(destination[axis]));
                }
                if finished {
                    assert_eq!(edges, destination);
                    assert!(f64::from(frame) / f64::from(hz) < 0.4);
                    assert_eq!(spring.velocities, [0.0; 4]);
                    break;
                }
                previous = edges;
            }
            assert!(finished);
        }
    }
}

#[test]
fn subpixel_tail_finishes_without_waiting_for_velocity_to_decay() {
    let mut spring = ResizeSpring {
        values: [280.2, 100.2, 1919.6, 1439.6],
        velocities: [-4.0, -4.0, 8.0, 8.0],
        target: [280.0, 100.0, 1920.0, 1440.0]
    };
    assert!(spring.advance(0.0));
    assert_eq!(spring.values, spring.target);
    assert_eq!(spring.velocities, [0.0; 4]);
}
