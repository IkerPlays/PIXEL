use pixel_engine::game::{Game, Input, Level, Tile};
use pixel_engine::{web, App};
use pixel_ui::testing::Harness;

const RIGHT: Input = Input {
    left: false,
    right: true,
    jump: false,
};

fn play(game: &mut Game, input: Input, steps: usize) {
    for _ in 0..steps {
        game.step(input);
    }
}

#[test]
fn the_player_falls_walks_jumps_and_wins() {
    let level = Level::empty("t");
    let mut game = Game::new(&level);
    play(&mut game, Input::default(), 60);
    assert!(game.grounded);
    let floor = game.y;
    game.step(Input {
        jump: true,
        ..Input::default()
    });
    play(&mut game, Input::default(), 10);
    assert!(game.y < floor - 1.0);
    play(&mut game, Input::default(), 120);
    assert!((game.y - floor).abs() < 0.01);
    play(&mut game, RIGHT, 600);
    assert!(game.won && game.deaths == 0);
}

#[test]
fn spikes_enemies_coins_and_walls() {
    let mut level = Level::empty("t");
    level.set(5, 14, Tile::Coin);
    level.set(8, 14, Tile::Spike);
    let mut game = Game::new(&level);
    let mut got = 0;
    for _ in 0..90 {
        game.step(RIGHT);
        got = got.max(game.coins);
    }
    assert_eq!((got, game.deaths), (1, 1));
    // A wall stops the player.
    let mut level = Level::empty("t");
    level.set(6, 14, Tile::Wall);
    let mut game = Game::new(&level);
    play(&mut game, RIGHT, 200);
    assert!(game.x < 6.0 - 0.69);
    // An enemy walking into a standing player is a death.
    let mut level = Level::empty("t");
    level.set(6, 14, Tile::Enemy);
    let mut game = Game::new(&level);
    play(&mut game, Input::default(), 150);
    assert!(game.deaths >= 1);
    level.set(9, 3, Tile::Start);
    assert_eq!(level.tiles.iter().filter(|&&t| t == Tile::Start).count(), 1);
}

#[test]
fn export_projects_and_window() {
    let page = web::html(&[Level::empty("</script><b>")]).unwrap();
    assert_eq!(page.matches("</script>").count(), 1);
    assert!(page.contains("<title>&lt;/script&gt;&lt;b&gt;</title>"));
    let dir = std::env::temp_dir().join(format!("pixel-engine-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = App::default();
    app.level_mut().set(1, 1, Tile::Wall);
    app.commit();
    app.save_project(&dir.join("l")).unwrap();
    let mut back = App::default();
    back.open_project(&dir.join("l.pixel")).unwrap();
    assert_eq!(back.levels, app.levels);
    app.undo();
    assert_eq!(app.levels, [Level::demo()]);
    std::fs::remove_dir_all(dir).unwrap();
    for width in [1280.0, 420.0] {
        let mut app = App::default();
        app.play();
        let mut h = Harness::new(app, width, 800.0);
        assert!(h.frame(Vec::new()) > 5);
    }
}

/// Tries short bursts of every button combination from every new place.
#[test]
fn the_demo_level_can_be_finished_and_every_coin_taken() {
    let level = Level::demo();
    let mut missing: std::collections::HashSet<usize> = (0..level.tiles.len())
        .filter(|&i| level.tiles[i] == Tile::Coin)
        .collect();
    let mut queue = std::collections::VecDeque::from([Game::new(&level)]);
    let mut seen = std::collections::HashSet::new();
    let mut won = false;
    while let Some(game) = queue.pop_front() {
        if won && missing.is_empty() {
            break;
        }
        for buttons in 0..6 {
            let input = Input {
                left: buttons % 3 == 1,
                right: buttons % 3 == 2,
                jump: buttons >= 3,
            };
            let mut next = game.clone();
            play(&mut next, input, 8);
            won |= next.won;
            missing.retain(|&i| next.level.tiles[i] == Tile::Coin);
            let place = (
                (next.x * 4.0) as i32,
                (next.y * 4.0) as i32,
                next.grounded,
                next.enemies.len(),
            );
            if next.deaths == 0 && !next.won && seen.insert(place) {
                queue.push_back(next);
            }
        }
    }
    let places: Vec<(usize, usize)> = missing
        .iter()
        .map(|i| (i % level.width, i / level.width))
        .collect();
    assert!(won, "the flag cannot be reached");
    assert!(places.is_empty(), "coins out of reach: {places:?}");
}

#[test]
fn the_flag_leads_to_the_next_level_and_old_projects_open() {
    let mut app = App::default();
    app.add_level("Two");
    app.add_level("Three");
    assert_eq!((app.levels.len(), app.current), (3, 2));
    app.delete_level();
    app.current = 0;
    app.play();
    let game = app.game.as_mut().unwrap();
    (game.won, game.deaths) = (true, 4);
    app.advance();
    let game = app.game.as_ref().unwrap();
    assert!(!game.won && game.deaths == 4);
    assert_eq!(game.level.name, "Two");
    // The last flag stays won.
    app.game.as_mut().unwrap().won = true;
    app.advance();
    assert!(app.game.as_ref().unwrap().won);

    let path = std::env::temp_dir().join(format!("pixel-engine-old-{}.pixel", std::process::id()));
    let mut old = pixel_project::Project::new("pixel-engine", "old");
    let level = serde_json::to_vec(&Level::empty("Old")).unwrap();
    old.entries.insert("level.json".into(), level);
    old.save(&path).unwrap();
    app.open_project(&path).unwrap();
    assert_eq!(app.levels, [Level::empty("Old")]);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn a_spring_throws_higher_than_a_jump() {
    let top = |level: &Level, input: Input| {
        let mut game = Game::new(level);
        play(&mut game, Input::default(), 30);
        let floor = game.y;
        let mut highest = floor;
        for _ in 0..90 {
            game.step(input);
            highest = highest.min(game.y);
        }
        floor - highest
    };
    let flat = Level::empty("t");
    let jump = Input {
        jump: true,
        ..Input::default()
    };
    let mut sprung = Level::empty("t");
    sprung.set(2, 14, Tile::Spring);
    sprung.set(3, 14, Tile::Start);
    // Walking left onto the spring.
    let left = Input {
        left: true,
        ..Input::default()
    };
    assert!(top(&sprung, left) > top(&flat, jump) + 1.5);
}
