use super::{layer::*, refresh::*, *};
use gpui::{point, size, Bounds, DevicePixels, ImageId, ScaledPixels};
use std::sync::{atomic::AtomicUsize, Arc};
use std::time::Duration;

/// An image of a test's own.
fn id() -> ImageId {
    static IDS: AtomicUsize = AtomicUsize::new(0);
    ImageId(IDS.fetch_add(1, Ordering::Relaxed))
}

/// The pixels a frame with the image sends to its texture.
fn sent(id: ImageId) -> Option<Vec<u8>> {
    let mut sent = None;
    frame(id, |_, _, pixels| sent = Some(pixels.to_vec()));
    sent
}

/// The place of a picture of 100 by 50 pixels.
fn place(all: [f32; 4], clip: [f32; 4], scale: f32) -> Option<Place> {
    let area = |[x, y, wide, high]: [f32; 4]| {
        Bounds::new(
            point(ScaledPixels(x), ScaledPixels(y)),
            size(ScaledPixels(wide), ScaledPixels(high)),
        )
    };
    let tile = Bounds::new(
        point(DevicePixels(0), DevicePixels(0)),
        size(DevicePixels(100), DevicePixels(50)),
    );
    place_of(area(all), area(clip), tile, scale, true)
}

#[test]
fn a_plane_fills_its_hole_and_shows_the_part_that_is_in_sight() {
    let window = [0., 0., 1000., 1000.];
    let whole = Place {
        at: [10, 20, 200, 100],
        part: [0., 0., 100., 50.],
    };
    assert_eq!(place([10., 20., 200., 100.], window, 1.), Some(whole));
    assert_eq!(
        place([20., 40., 400., 200.], window, 2.),
        Some(whole),
        "in the window's units"
    );
    let scrolled = Place {
        at: [10, 40, 200, 80],
        part: [0., 10., 100., 40.],
    };
    assert_eq!(
        place([10., 20., 200., 100.], [0., 40., 1000., 960.], 1.),
        Some(scrolled)
    );
    assert_eq!(place([10., -200., 200., 100.], window, 1.), None);
    assert_eq!(
        place([15., 15., 125., 62.5], window, 1.25).unwrap().at,
        [12, 12, 100, 50]
    );
    // Between two units it reaches under the window: a line of the desktop would show otherwise.
    let Place { at, part } = place([16., 15., 125., 62.5], window, 1.25).unwrap();
    assert_eq!(at, [12, 12, 101, 50]);
    assert!(part[0] < 0. && part[0] + part[2] > 100.);
}

#[test]
fn a_part_never_leaves_the_picture_which_would_end_the_connection() {
    for part in [
        [-0.8, 0., 101., 50.],
        [99.999, 49.999, 5., 5.],
        [200., -90., 1., 1.],
        [30.1, 7.3, 0., 0.],
    ] {
        let [left, top, wide, high] = inside(part, (100, 50));
        assert!(left >= 0. && top >= 0. && wide > 0. && high > 0., "{part:?}");
        assert!(left + wide <= 100. && top + high <= 50., "{part:?}");
    }
    assert_eq!(inside([-0.8, 0., 101., 50.], (100, 50)), [0., 0., 100., 50.]);
}

/// What the platform was told. It shows nothing until it has a place.
struct Fake(Arc<Mutex<Vec<String>>>, Option<Place>);

impl Fake {
    fn told(&self, what: String) -> bool {
        self.0.lock().push(what);
        self.1.is_some()
    }
}

impl Plane for Fake {
    fn turn(&mut self, slot: usize) -> bool {
        self.told(format!("file {slot}"))
    }
    fn draw(&mut self, pixels: &[u8]) -> bool {
        self.told(format!("pixels {}", pixels[0]))
    }
    fn ready(&mut self) {
        self.told("ready".into());
    }
    fn released(&mut self) {}
    fn free(&self, _: usize) -> bool {
        self.1.is_some()
    }
    fn mapped(&self) -> bool {
        self.1.is_some()
    }
    fn place(&mut self, places: &[Place]) {
        self.1 = places.first().copied();
    }
    fn raise(&self) {}
    fn follow(&mut self) {}
}

#[test]
fn a_plane_takes_new_pictures_without_a_frame_of_the_window() {
    let id = id();
    offer_pixels(id, 1, 1);
    assert_eq!((hole(id), draw(id, vec![1; 4])), (Hole::None, Drawn::Waiting));
    cut(id);
    assert_eq!(
        hole(id),
        Hole::Out,
        "nothing is cut out before there is something to see through it"
    );
    assert_eq!(sent(id), Some(vec![255; 4]));
    assert_eq!(
        draw(id, vec![2; 4]),
        Drawn::Done,
        "out of sight, a new picture costs nothing"
    );
    assert!(!free(id, 0), "and none is asked for");

    let told = Arc::<Mutex<Vec<String>>>::default();
    let make = |content: Content| {
        let Content::Pixels { bytes, .. } = content else {
            panic!()
        };
        assert_eq!(bytes, [2; 4], "it starts with the newest");
        Some(Box::new(Fake(told.clone(), None)) as Box<dyn Plane>)
    };
    with_plane(id, make, |plane| {
        plane.place(&[place([0., 0., 1., 1.], [0., 0., 1., 1.], 1.).unwrap()])
    });
    assert_eq!((hole(id), free(id, 0)), (Hole::Cut, true));
    assert_eq!((draw(id, vec![3; 4]), draw(id, vec![3; 4])), (Drawn::Done, Drawn::Same));
    assert_eq!(sent(id), None);
    ready(id);
    assert_eq!(*told.lock(), ["pixels 3", "ready"]);

    withdraw(id);
    assert_eq!(
        Arc::strong_count(&told),
        2,
        "the window's last frame may still show its hole"
    );
    take_gone();
    assert_eq!(Arc::strong_count(&told), 1);
}

fn see_through(width: u32, height: u32, pixels: Vec<u8>) -> ImageId {
    let id = id();
    offer_see_through(id, width, height);
    draw(id, pixels);
    id
}

fn spot(image: ImageId, all: Rect) -> Spot {
    Spot { image, all, seen: all }
}

/// The layer blurred everything when its edge was between two pixels of the screen.
#[test]
fn the_layer_starts_and_ends_on_whole_pixels_and_stays_while_it_can() {
    let id = id();
    let window = (1920, 1080);
    for scale in [1., 1.25, 1.5, 5. / 3., 2.] {
        let room = |spots: &[Spot], had| room(spots, had, scale, window).unwrap();
        let first = room(&[spot(id, [301, 203, 331, 233]), spot(id, [401, 703, 431, 733])], None);
        for n in 0..4 {
            let pixels = [
                first.at[0],
                first.at[1],
                first.at[2] - first.at[0],
                first.at[3] - first.at[1],
            ][n];
            let units = first.units[n] as f32 * scale;
            assert!((units - pixels as f32).abs() < 0.01, "{scale}: {first:?}");
        }
        assert!(first.at[0] <= 301 && first.at[1] <= 203 && first.at[2] >= 431 && first.at[3] >= 733);
        // Scrolled a little.
        assert_eq!(
            room(
                &[spot(id, [301, 210, 331, 240]), spot(id, [401, 690, 431, 720])],
                Some(first)
            ),
            first
        );
        assert_ne!(
            room(&[spot(id, [301, 903, 331, 933])], Some(first)),
            first,
            "it went out of it"
        );
        assert_ne!(
            room(&[spot(id, [301, 303, 331, 333])], Some(first)),
            first,
            "nearly all of it is empty"
        );
        let edge = room(&[spot(id, [1900, 1060, 1920, 1080])], None);
        assert!(edge.at[2] <= 1920 + 5 && edge.at[3] <= 1080 + 5, "{scale}: {edge:?}");
    }
    assert_eq!(room(&[], None, 1., window), None);
}

#[test]
fn images_on_the_layer_are_cut_and_go_over_each_other() {
    let red = Newest {
        width: 2,
        height: 2,
        bytes: &[0, 0, 200, 255].repeat(4),
        version: 1,
    };
    let half = Newest {
        width: 1,
        height: 1,
        bytes: &[200, 0, 0, 128],
        version: 1,
    };
    let ids = [id(), id()];
    let cut = Spot {
        image: ids[0],
        all: [1, 1, 5, 5],
        seen: [1, 2, 5, 5],
    };
    let spots = [cut, spot(ids[1], [3, 3, 6, 6])];
    let mut blocks = Blocks::default();
    assert!(blocks.ready(&spots[0], Some(red)) && blocks.ready(&spots[1], Some(half)));
    assert!(!blocks.ready(&spots[0], None), "its image is gone");
    let whole = [0, 0, 8, 8];
    let mut out = vec![9; 8 * 8 * 4];
    blocks.paint(&mut out, whole, whole, &spots);
    let at = |out: &[u8], x: usize, y: usize| out[(y * 8 + x) * 4..][..4].to_vec();
    assert_eq!(at(&out, 0, 0), [0; 4], "nothing is left of what was there");
    assert_eq!(at(&out, 2, 1), [0; 4], "the list ends above it");
    assert_eq!(at(&out, 2, 2), [0, 0, 200, 255], "as large as it is shown");
    assert_eq!(at(&out, 5, 5), [100, 0, 0, 128], "as strong as it covers");
    assert_eq!(at(&out, 4, 4), [100, 0, 100, 255], "the lower one shows through");
    // Only a part again: the rest stays.
    out.fill(7);
    blocks.paint(&mut out, whole, [4, 4, 100, 5], &spots);
    assert_eq!((at(&out, 4, 4), at(&out, 4, 3)), (vec![100, 0, 100, 255], vec![7; 4]));
    // A room that is elsewhere.
    let mut out = vec![0; 4 * 4 * 4];
    blocks.paint(&mut out, [4, 4, 8, 8], [4, 4, 8, 8], &spots);
    assert_eq!(out[..4], [100, 0, 100, 255]);
    blocks.keep(&spots[1..]);
    out.fill(0);
    blocks.paint(&mut out, [0, 0, 4, 4], [0, 0, 4, 4], &spots);
    assert_eq!(out[(2 * 4 + 2) * 4..][..4], [0; 4], "it is forgotten");
}

#[test]
fn a_part_that_changed_is_painted_once() {
    let mut parts = vec![[0, 0, 10, 10]];
    note(&mut parts, [2, 2, 5, 5]);
    note(&mut parts, [2, 2, 15, 5]);
    assert_eq!(parts, [[0, 0, 10, 10], [2, 2, 15, 5]]);
}

/// The layer as the platform was told of it.
struct Shared {
    told: Told,
    can: bool,
    spots: Vec<Spot>,
}

type Told = Arc<Mutex<Vec<String>>>;

impl Sheet for Shared {
    fn place(&mut self, spots: Vec<Spot>, _: Option<Room>, _: &Images) -> bool {
        self.told.lock().push(format!("{} placed", spots.len()));
        self.spots = spots;
        self.can
    }
    fn changed(&mut self, images: &Images) {
        let all = self
            .spots
            .iter()
            .filter_map(|spot| Some(images.newest(spot.image)?.bytes[0]));
        self.told.lock().push(format!("shows {:?}", all.collect::<Vec<_>>()));
    }
    fn ready(&mut self, _: &Images) {}
    fn released(&mut self, _: &Images) {}
    fn free(&self) -> bool {
        true
    }
    fn has(&self, id: ImageId) -> bool {
        self.spots.iter().any(|spot| spot.image == id)
    }
    fn room(&self) -> Option<Room> {
        None
    }
    fn follow(&mut self) {}
}

/// A surface for each emote cost the desktop more than the window saved.
#[test]
fn small_images_share_a_surface_and_are_the_windows_again_without_it() {
    planes(|_| true);
    let ids = [1, 2].map(|n| see_through(1, 1, vec![n; 4]));
    let key = u64::MAX;
    let told = Told::default();
    let put = |can: bool, ids: &[ImageId]| {
        let make = || {
            Some(Box::new(Shared {
                told: told.clone(),
                can,
                spots: vec![],
            }) as Box<dyn Sheet>)
        };
        let spots = ids.iter().map(|id| spot(*id, [0, 0, 1, 1])).collect();
        spread(key, make, spots, |_| None);
    };
    put(true, &[]);
    assert!(told.lock().is_empty(), "it isn't made for nothing");
    put(true, &ids);
    assert_eq!(ids.map(hole), [Hole::Out; 2]);
    assert_eq!(draw(ids[0], vec![5; 4]), Drawn::Done, "the window has nothing to do");
    assert_eq!(draw(ids[1], vec![6; 4]), Drawn::Done);
    assert!(free(ids[0], 0) && in_sight(ids[0]));
    flush();
    // Another test may have had it shown as well.
    assert!(told.lock().contains(&"shows [5, 6]".into()), "both at once");
    // A menu is over one of them: that one is the window's.
    lift(ids[0], |_| None, None);
    put(true, &ids[1..]);
    assert_eq!(ids.map(hole), [Hole::None, Hole::Out]);
    assert_eq!(sent(ids[0]), Some(vec![5; 4]), "with its newest picture");
    drop_sheet(key);
    put(false, &ids);
    assert_eq!(ids.map(hole), [Hole::None; 2], "the desktop has no room for it");
    drop_sheet(key);
    ids.into_iter().for_each(withdraw);
}

#[test]
fn an_image_that_changes_is_presented_once_by_the_window_that_has_it() {
    let [ours, other] = [0, 1].map(|_| id());
    offer_pixels(ours, 1, 1);
    offer(other, vec![]);
    assert_eq!(draw(ours, vec![1; 4]), Drawn::Waiting, "it isn't on screen yet");
    assert_eq!(turn(other, 1), Drawn::Waiting);
    painted(ours, Shown::Yes);
    painted(other, Shown::Yes);
    assert_eq!(
        sent(ours),
        Some(vec![1; 4]),
        "what came before the first frame isn't lost"
    );
    assert_eq!(draw(ours, vec![1; 4]), Drawn::Same);
    assert_eq!(
        draw(ours, vec![1; 8]),
        Drawn::Same,
        "pixels of another size are refused"
    );
    assert_eq!(draw(ours, vec![2; 4]), Drawn::Live);
    assert_eq!((turn(other, 2), turned()), (Drawn::Live, true));
    assert_eq!((sent(other), slot(other)), (None, 2));
    assert!(turned(), "another window's frame doesn't take this one's");
    assert_eq!((sent(ours), sent(ours)), (Some(vec![2; 4]), None));
    assert!(!turned());
    withdraw(ours);
    withdraw(other);
    assert_eq!(draw(ours, vec![3; 4]), Drawn::Waiting);
}

/// An idle window on Windows was woken at every refresh of the screen.
#[test]
fn refreshes_stop_while_nothing_is_drawn_and_go_on_with_the_next_thing() {
    let refresh = Arc::new(Refresh::default());
    let ticks = || (0..100).take_while(|_| refresh.rest(Duration::ZERO)).count();
    assert_eq!(ticks(), IDLE as usize);
    assert!(!refresh.rest(Duration::ZERO), "it stays so");
    refresh.wake();
    assert_eq!(ticks(), IDLE as usize);
    refresh.rest(Duration::ZERO);
    let thread = std::thread::spawn({
        let refresh = refresh.clone();
        move || refresh.rest(Duration::from_secs(60))
    });
    while !thread.is_finished() {
        refresh.wake();
        std::thread::yield_now();
    }
    assert!(thread.join().unwrap(), "it doesn't wait to the end");
}
