//! Partial redraws (`Frame`) must give exactly the picture a full redraw
//! gives, frame after frame, while the pointer moves over real widgets.

use limitless_ui::prelude::*;

const W: usize = 900;
const H: usize = 700;

fn font() -> Text {
    Text::from_bytes(include_bytes!("fonts/DejaVuSans.ttf").to_vec()).unwrap()
}

fn page() -> Stack {
    let page = Stack::vertical().spacing(12.0).padding(16.0);
    let toolbar = Flow::new().spacing(8.0);
    for i in 0..6 {
        toolbar.add(&Button::new(format!("Action {i}")));
    }
    page.add(&toolbar);
    let row = Stack::horizontal().spacing(12.0);
    row.add(&CheckBox::new("Check"));
    row.add(&Slider::new(0.0, 100.0));
    row.add(&ProgressRing::new());
    row.add(&ColorPicker::new());
    page.add(&row);
    let form = Grid::new(4).spacing(8.0);
    for i in 0..4 {
        form.add(&Label::new(format!("Field {i}")));
        form.add(&TextBox::new());
    }
    page.add(&form);
    let rows: Vec<[String; 2]> = (0..30).map(|i| [format!("row {i}"), format!("{}", i * 7)]).collect();
    page.add(&Table::new(["Name", "Value"]).rows(rows));
    page
}

#[test]
fn partial_redraws_match_full_redraws() {
    let text = font();
    let page = page();
    page.layout(&text, Point::ZERO, Constraints::tight(Size::new(W as f32, H as f32)));
    let paint = |canvas: &mut Canvas, input: &Input| {
        canvas.clear(Color::rgb(0xf0f0f0));
        page.paint(canvas, input);
    };

    let mut frame = Frame::new();
    let mut full = vec![0u32; W * H];
    // The pointer sweeps across the page, hovering one widget after another.
    let path: Vec<Option<Point>> = (0..40)
        .map(|i| Some(Point::new(20.0 + i as f32 * 21.0, 20.0 + i as f32 * 16.0)))
        .chain([None])
        .collect();
    let mut partial_frames = 0;
    for mouse in path {
        let input = Input { mouse, ..Input::default() };
        let damage = frame.render(W, H, 1.0, &text, |c| paint(c, &input));
        if damage.iter().map(|r| r.w * r.h).sum::<usize>() < W * H {
            partial_frames += 1;
        }
        full.fill(0);
        paint(&mut Canvas::new(&mut full, W, H, 1.0, &text), &input);
        let diff = frame.pixels().iter().zip(&full).filter(|(a, b)| a != b).count();
        assert_eq!(diff, 0, "{diff} pixels differ with the pointer at {mouse:?}");
    }
    assert!(partial_frames > 30, "only {partial_frames} frames were partial");
}
