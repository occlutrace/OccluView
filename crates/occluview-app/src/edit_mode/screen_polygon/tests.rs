use eframe::egui;

use super::super::test_fixtures::box_polygon;
use super::{ScreenPoint, polygon_contains, triangle_intersects_polygon};

fn point_in_polygon(point: egui::Pos2, polygon: &[egui::Pos2]) -> bool {
    let polygon: Vec<ScreenPoint> = polygon.iter().copied().map(ScreenPoint::new).collect();
    polygon_contains(ScreenPoint::new(point), &polygon)
}

#[test]
fn point_in_polygon_handles_box_and_concave_outlines() {
    let box_poly = box_polygon(egui::pos2(10.0, 10.0), egui::pos2(20.0, 30.0));
    assert!(point_in_polygon(egui::pos2(15.0, 20.0), &box_poly));
    assert!(!point_in_polygon(egui::pos2(5.0, 20.0), &box_poly));
    assert!(!point_in_polygon(egui::pos2(25.0, 20.0), &box_poly));
    assert!(!point_in_polygon(egui::pos2(15.0, 40.0), &box_poly));

    let concave = vec![
        egui::pos2(0.0, 0.0),
        egui::pos2(30.0, 0.0),
        egui::pos2(30.0, 10.0),
        egui::pos2(10.0, 10.0),
        egui::pos2(10.0, 30.0),
        egui::pos2(0.0, 30.0),
    ];
    assert!(point_in_polygon(egui::pos2(5.0, 20.0), &concave));
    assert!(point_in_polygon(egui::pos2(20.0, 5.0), &concave));
    assert!(!point_in_polygon(egui::pos2(20.0, 20.0), &concave));
}

#[test]
fn an_empty_outline_intersects_no_triangle() {
    assert!(!triangle_intersects_polygon(
        ScreenPoint::new(egui::pos2(0.0, 0.0)),
        ScreenPoint::new(egui::pos2(10.0, 0.0)),
        ScreenPoint::new(egui::pos2(0.0, 10.0)),
        &[]
    ));
}
