pub mod demo;
pub mod schema;

pub use demo::{build_demo_scene, DemoScene};
pub use schema::{
    find_dismiss_ids_at, parse_batch_lenient, Annotation, AnnotationBatch, AnnotationColor,
    AnnotationOp, AnnotationStore, HighlightShape, NormalizedPoint, NormalizedRect,
    OverlaySnapshot, SurfaceTone,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn make_highlight(
        id: &str,
        x: f64,
        y: f64,
        dismiss_on_click: bool,
        group: Option<&str>,
    ) -> Annotation {
        Annotation::Highlight {
            id: id.into(),
            rect: NormalizedRect {
                x,
                y,
                w: 100.0,
                h: 50.0,
            },
            shape: HighlightShape::Box,
            label: None,
            color: AnnotationColor::Amber,
            dismiss_on_click,
            group: group.map(str::to_string),
        }
    }

    fn make_badge(
        id: &str,
        x: f64,
        y: f64,
        step: u32,
        dismiss_on_click: bool,
        group: Option<&str>,
    ) -> Annotation {
        Annotation::StepBadge {
            id: id.into(),
            at: NormalizedPoint::new(x, y),
            step,
            label: None,
            color: AnnotationColor::Cyan,
            dismiss_on_click,
            group: group.map(str::to_string),
        }
    }

    #[test]
    fn switching_workspaces_hides_and_restores_annotations_and_dismiss_state() {
        let mut store = AnnotationStore::default();
        assert!(store.set_active_workspace(Some("hypr:4".into())));
        // Setting the same workspace is a no-op and does not bump revision
        let rev_before = store.snapshot().revision;
        assert!(!store.set_active_workspace(Some("hypr:4".into())));
        assert_eq!(store.snapshot().revision, rev_before);

        let snap_a = store.apply_batch(
            AnnotationBatch {
                op: AnnotationOp::ReplaceAll,
                annotations: vec![
                    make_highlight("a-hl", 200.0, 200.0, true, Some("step-1")),
                    make_badge("a-sb", 190.0, 190.0, 1, false, Some("step-1")),
                ],
                remove_ids: vec![],
                summary: Some("Workspace 4 walkthrough".into()),
            },
            None,
            Some("hypr:4".into()),
        );
        assert_eq!(snap_a.annotations.len(), 2);
        assert_eq!(snap_a.summary.as_deref(), Some("Workspace 4 walkthrough"));
        assert!(store.has_dismiss_on_click());

        // Switch to empty Workspace B ("hypr:1") -> immediately hidden and click binds disarmed
        assert!(store.set_active_workspace(Some("hypr:1".into())));
        let snap_b = store.snapshot();
        assert!(snap_b.annotations.is_empty());
        assert_eq!(snap_b.summary, None);
        assert!(!store.has_dismiss_on_click());

        // Switch back to Workspace A ("hypr:4") -> 100% restored in exact order
        assert!(store.set_active_workspace(Some("hypr:4".into())));
        let snap_restored = store.snapshot();
        let restored_ids: Vec<&str> = snap_restored
            .annotations
            .iter()
            .map(Annotation::id)
            .collect();
        assert_eq!(restored_ids, vec!["a-hl", "a-sb"]);
        assert_eq!(
            snap_restored.summary.as_deref(),
            Some("Workspace 4 walkthrough")
        );
        assert!(store.has_dismiss_on_click());
    }

    #[test]
    fn replace_all_on_workspace_b_preserves_workspace_a_and_clear_clears_all() {
        let mut store = AnnotationStore::default();
        store.set_active_workspace(Some("hypr:4".into()));
        store.apply_batch(
            AnnotationBatch {
                op: AnnotationOp::ReplaceAll,
                annotations: vec![
                    make_highlight("shared-id", 100.0, 100.0, true, Some("step-1")),
                    make_badge("a-only", 300.0, 300.0, 2, false, None),
                ],
                remove_ids: vec![],
                summary: Some("On A".into()),
            },
            None,
            Some("hypr:4".into()),
        );

        // Switch to Workspace B and replace_all (even with a colliding ID!)
        store.set_active_workspace(Some("hypr:1".into()));
        let snap_b = store.apply_batch(
            AnnotationBatch {
                op: AnnotationOp::ReplaceAll,
                annotations: vec![make_highlight("shared-id", 600.0, 600.0, false, None)],
                remove_ids: vec![],
                summary: Some("On B".into()),
            },
            None,
            Some("hypr:1".into()),
        );
        assert_eq!(snap_b.annotations.len(), 1);
        assert_eq!(snap_b.annotations[0].id(), "shared-id");
        assert!(!store.has_dismiss_on_click());

        // Workspace A is completely untouched!
        store.set_active_workspace(Some("hypr:4".into()));
        let snap_a = store.snapshot();
        let ids_a: Vec<&str> = snap_a.annotations.iter().map(Annotation::id).collect();
        assert_eq!(ids_a, vec!["shared-id", "a-only"]);
        assert_eq!(snap_a.summary.as_deref(), Some("On A"));
        assert!(store.has_dismiss_on_click());

        // `clear` clears ALL workspaces unambiguously
        let cleared = store.apply_batch(
            AnnotationBatch {
                op: AnnotationOp::Clear,
                annotations: vec![],
                remove_ids: vec![],
                summary: None,
            },
            None,
            Some("hypr:4".into()),
        );
        assert!(cleared.annotations.is_empty());
        assert!(!store.has_dismiss_on_click());

        store.set_active_workspace(Some("hypr:1".into()));
        assert!(store.snapshot().annotations.is_empty());
    }

    #[test]
    fn dismiss_at_only_hits_active_workspace_and_expands_group_within_workspace() {
        let mut store = AnnotationStore::default();
        store.set_active_workspace(Some("hypr:4".into()));
        store.apply_batch(
            AnnotationBatch {
                op: AnnotationOp::ReplaceAll,
                annotations: vec![
                    make_highlight("s1-hl", 200.0, 200.0, true, Some("step-1")),
                    make_badge("s1-sb", 190.0, 190.0, 1, false, Some("step-1")),
                    make_highlight("s2-hl", 600.0, 600.0, true, Some("step-2")),
                    make_badge("s2-sb", 590.0, 590.0, 2, false, Some("step-2")),
                ],
                remove_ids: vec![],
                summary: Some("Two steps".into()),
            },
            None,
            Some("hypr:4".into()),
        );

        // Also put an annotation with the same group name ("step-1") on Workspace B
        store.set_active_workspace(Some("hypr:1".into()));
        store.apply_batch(
            AnnotationBatch {
                op: AnnotationOp::ReplaceAll,
                annotations: vec![make_highlight("b-hl", 750.0, 750.0, true, Some("step-1"))],
                remove_ids: vec![],
                summary: Some("On B".into()),
            },
            None,
            Some("hypr:1".into()),
        );

        // Clicking Workspace A's target coordinates while on Workspace B must NOT hit A!
        assert!(store.dismiss_at(250.0, 225.0).is_none());

        // Switch back to Workspace A and click step-1 -> dismisses step-1 group ONLY on A,
        // keeping step-2 on A and step-1 on B completely intact!
        store.set_active_workspace(Some("hypr:4".into()));
        let (dismissed_count, snap_a_after) = store
            .dismiss_at(250.0, 225.0)
            .expect("should hit step-1 on Workspace A");
        assert_eq!(dismissed_count, 2);
        let ids_a_after: Vec<&str> = snap_a_after
            .annotations
            .iter()
            .map(Annotation::id)
            .collect();
        assert_eq!(ids_a_after, vec!["s2-hl", "s2-sb"]);
        assert!(store.has_dismiss_on_click());

        // Verify Workspace B's "step-1" annotation was NOT touched!
        store.set_active_workspace(Some("hypr:1".into()));
        let snap_b_after = store.snapshot();
        let ids_b_after: Vec<&str> = snap_b_after
            .annotations
            .iter()
            .map(Annotation::id)
            .collect();
        assert_eq!(ids_b_after, vec!["b-hl"]);
    }

    #[test]
    fn untagged_annotations_remain_visible_across_workspaces() {
        let mut store = AnnotationStore::default();
        store.set_active_workspace(Some("hypr:4".into()));
        store.apply_batch(
            AnnotationBatch {
                op: AnnotationOp::Upsert,
                annotations: vec![make_badge("global-1", 50.0, 50.0, 1, false, None)],
                remove_ids: vec![],
                summary: None,
            },
            None,
            None,
        );
        assert_eq!(store.snapshot().annotations.len(), 1);
        store.set_active_workspace(Some("hypr:2".into()));
        assert_eq!(store.snapshot().annotations.len(), 1);
        assert_eq!(store.snapshot().annotations[0].id(), "global-1");
    }

    #[test]
    fn surface_tone_is_isolated_per_workspace() {
        let mut store = AnnotationStore::default();

        // Workspace 2 is dark
        store.set_active_workspace(Some("hypr:2".into()));
        let snap_ws2 = store.apply_batch(
            AnnotationBatch {
                op: AnnotationOp::ReplaceAll,
                annotations: vec![make_highlight("ws2-hl", 100.0, 100.0, false, None)],
                remove_ids: vec![],
                summary: Some("Dark WS 2".into()),
            },
            Some(SurfaceTone::Dark),
            Some("hypr:2".into()),
        );
        assert_eq!(snap_ws2.surface_tone, SurfaceTone::Dark);

        // Switch to Workspace 1 and draw with light surface_tone
        store.set_active_workspace(Some("hypr:1".into()));
        let snap_ws1 = store.apply_batch(
            AnnotationBatch {
                op: AnnotationOp::ReplaceAll,
                annotations: vec![make_highlight("ws1-hl", 300.0, 300.0, false, None)],
                remove_ids: vec![],
                summary: Some("Light WS 1".into()),
            },
            Some(SurfaceTone::Light),
            Some("hypr:1".into()),
        );
        assert_eq!(snap_ws1.surface_tone, SurfaceTone::Light);

        // Switch back to Workspace 2 -> must still be Dark!
        store.set_active_workspace(Some("hypr:2".into()));
        assert_eq!(store.snapshot().surface_tone, SurfaceTone::Dark);

        // set_surface_tone updates ONLY the active workspace and reports whether it changed
        assert!(!store.set_surface_tone(SurfaceTone::Dark));
        assert!(store.set_surface_tone(SurfaceTone::Light));
        assert_eq!(store.snapshot().surface_tone, SurfaceTone::Light);

        // Unseen Workspace 3 falls back to default (Dark)
        store.set_active_workspace(Some("hypr:3".into()));
        assert_eq!(store.snapshot().surface_tone, SurfaceTone::Dark);
    }

    #[test]
    fn upsert_is_isolated_per_workspace_and_does_not_steal_matching_ids() {
        let mut store = AnnotationStore::default();
        store.set_active_workspace(Some("hypr:2".into()));
        store.apply_batch(
            AnnotationBatch {
                op: AnnotationOp::ReplaceAll,
                annotations: vec![make_highlight("two", 100.0, 100.0, false, None)],
                remove_ids: vec![],
                summary: Some("WS 2".into()),
            },
            None,
            Some("hypr:2".into()),
        );

        // Upsert an annotation with the same id "two" on Workspace 1
        store.set_active_workspace(Some("hypr:1".into()));
        let snap_ws1 = store.apply_batch(
            AnnotationBatch {
                op: AnnotationOp::Upsert,
                annotations: vec![make_highlight("two", 600.0, 600.0, true, None)],
                remove_ids: vec![],
                summary: Some("WS 1".into()),
            },
            None,
            Some("hypr:1".into()),
        );
        assert_eq!(snap_ws1.annotations.len(), 1);
        match &snap_ws1.annotations[0] {
            Annotation::Highlight { rect, .. } => assert_eq!(rect.x, 600.0),
            other => panic!("expected highlight, got {other:?}"),
        }

        // Workspace 2's "two" must still exist with its original coordinates!
        store.set_active_workspace(Some("hypr:2".into()));
        let snap_ws2 = store.snapshot();
        assert_eq!(snap_ws2.annotations.len(), 1);
        match &snap_ws2.annotations[0] {
            Annotation::Highlight { rect, .. } => assert_eq!(rect.x, 100.0),
            other => panic!("expected highlight, got {other:?}"),
        }

        // Upsert remove_ids on Workspace 1 must NOT delete "two" on Workspace 2
        store.set_active_workspace(Some("hypr:1".into()));
        let snap_ws1_removed = store.apply_batch(
            AnnotationBatch {
                op: AnnotationOp::Upsert,
                annotations: vec![],
                remove_ids: vec!["two".into()],
                summary: None,
            },
            None,
            Some("hypr:1".into()),
        );
        assert!(snap_ws1_removed.annotations.is_empty());

        store.set_active_workspace(Some("hypr:2".into()));
        assert_eq!(store.snapshot().annotations.len(), 1);
        assert_eq!(store.snapshot().annotations[0].id(), "two");
    }

    #[test]
    fn remove_op_is_isolated_per_workspace_and_preserves_same_id_on_other_workspaces() {
        let mut store = AnnotationStore::default();

        // Put "two" on WS 2 with its own summary
        store.set_active_workspace(Some("hypr:2".into()));
        store.apply_batch(
            AnnotationBatch {
                op: AnnotationOp::ReplaceAll,
                annotations: vec![make_highlight("two", 120.0, 120.0, false, None)],
                remove_ids: vec![],
                summary: Some("WS 2 note".into()),
            },
            None,
            Some("hypr:2".into()),
        );

        // Put a global (workspace-untagged) annotation as well
        store.apply_batch(
            AnnotationBatch {
                op: AnnotationOp::Upsert,
                annotations: vec![make_badge("global-pin", 40.0, 40.0, 1, false, None)],
                remove_ids: vec![],
                summary: None,
            },
            None,
            None,
        );

        // Put colliding "two" + "ws1-keep" on WS 1
        store.set_active_workspace(Some("hypr:1".into()));
        store.apply_batch(
            AnnotationBatch {
                op: AnnotationOp::ReplaceAll,
                annotations: vec![
                    make_highlight("two", 640.0, 640.0, true, None),
                    make_badge("ws1-keep", 500.0, 500.0, 2, false, None),
                ],
                remove_ids: vec![],
                summary: Some("WS 1 note".into()),
            },
            None,
            Some("hypr:1".into()),
        );

        // op: "remove" on WS 1 removes WS 1's "two" and global "global-pin",
        // leaving "ws1-keep" on WS 1 and WS 2's "two" + summary untouched!
        let snap_ws1 = store.apply_batch(
            AnnotationBatch {
                op: AnnotationOp::Remove,
                annotations: vec![],
                remove_ids: vec!["two".into(), "global-pin".into()],
                summary: None,
            },
            None,
            Some("hypr:1".into()),
        );
        let ws1_ids: Vec<&str> = snap_ws1.annotations.iter().map(Annotation::id).collect();
        assert_eq!(ws1_ids, vec!["ws1-keep"]);
        assert_eq!(snap_ws1.summary.as_deref(), Some("WS 1 note"));

        // Verify WS 2 still has its own "two" with original coordinates and summary!
        store.set_active_workspace(Some("hypr:2".into()));
        let snap_ws2 = store.snapshot();
        assert_eq!(snap_ws2.annotations.len(), 1);
        assert_eq!(snap_ws2.annotations[0].id(), "two");
        match &snap_ws2.annotations[0] {
            Annotation::Highlight { rect, .. } => assert_eq!(rect.x, 120.0),
            other => panic!("expected highlight, got {other:?}"),
        }
        assert_eq!(snap_ws2.summary.as_deref(), Some("WS 2 note"));
    }
}
