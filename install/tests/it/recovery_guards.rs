//! Guard contracts for interrupted installer recovery (TECHNICAL 3.6, 3.8 and 8.5).

use crate::support::Fx;
use crate::support::unit::case;

#[test]
fn active_swap_requires_a_checked_destination() {
    let fx = Fx::new();
    let units = fx.units_in_home(&[
        (
            "unchecked",
            r#"
            mkdir -p "$HOME/.local/bin"
            SWAP_ACTIVE=1
            FOLDERS_RESOLVED=
            recovery_allowed "$HOME/.local/bin/watane" "$$"
        "#,
        ),
        (
            "checked",
            r#"
            mkdir -p "$HOME/.local/bin"
            SWAP_ACTIVE=1
            FOLDERS_RESOLVED="resolved .local/bin $HOME_R/.local/bin"
            recovery_allowed "$HOME/.local/bin/watane" "$$"
        "#,
        ),
    ]);
    assert_eq!(case(&units, "unchecked").code, 1);
    assert_eq!(case(&units, "checked").code, 0);
}

#[test]
fn recovery_callers_obey_the_destination_check() {
    let fx = Fx::new();
    // Isolate the callers from the path policy so that each gate is tested
    // independently. All fixtures stay at ordinary paths in the test home.
    // `fixture` rebuilds the files each case works on: a case that undoes the swap
    // retires them, and a later case must not inherit that.
    let prelude = r#"
        check_home
        set_entries
        bin=$HOME/.local/bin/watane
        pid=99999999
        pid_gone() { return 0; }
        recovery_allowed() { [ "$1" != "$denied" ]; }
        fixture() {
            rm -rf "$SHAREW" "${bin%/*}" "$RECEIPT"
            mkdir -p "$SHAREW" "${bin%/*}"
            : >"$bin"
            printf 'watane-receipt 1\nversion 0.1.0\npath %s\n' "$bin" >"$RECEIPT.new.$pid"
            printf 'new %s\nmoved %s\n' "$bin" "$bin" >"$SHAREW/journal.$pid"
        }
    "#;
    let units = fx.units(
        prelude,
        &[],
        &[
            (
                "undo_receipt",
                r#"
                fixture
                denied=$RECEIPT
                read_journal() { echo 'entered undo journal'; J_OLD=; J_NEW=; }
                undo_swap "$pid"
            "#,
            ),
            (
                "undo_new_entry",
                r#"
                fixture
                denied=$bin
                undo_swap "$pid"
                test -f "$bin" && echo 'denied new entry retained'
            "#,
            ),
            (
                "undo_old_entry",
                r#"
                fixture
                denied=$bin
                : >"$bin.old.$pid"
                cp "$RECEIPT.new.$pid" "$RECEIPT"
                printf 'old %s\nmoved %s\n' "$bin" "$bin" >"$SHAREW/journal.$pid"
                undo_swap "$pid"
                test -f "$bin.old.$pid" && echo 'denied old entry retained'
            "#,
            ),
            (
                "stale_receipt",
                r#"
                fixture
                denied=$RECEIPT
                : >"$bin.new.$pid"
                clean_stale report
                rm -f "$bin.new.$pid"
            "#,
            ),
            (
                "stale_entry",
                r#"
                fixture
                denied=$bin
                : >"$bin.new.$pid"
                clean_stale report
                rm -f "$bin.new.$pid"
            "#,
            ),
            (
                "stale_journal_evidence",
                r#"
                fixture
                denied=
                : >"$bin.new.$pid"
                clean_stale
                test -f "$bin.new.$pid" && echo 'staging preserved'
                rm -f "$bin.new.$pid"
            "#,
            ),
            (
                "foreign_receipt",
                r#"
                fixture
                denied=$RECEIPT
                RELEASE=0.1.0
                check_foreign
            "#,
            ),
            (
                "foreign_entry",
                r#"
                fixture
                denied=$bin
                # A legacy journal has no readable receipt, so this isolates
                # the primary destination check from the staged-receipt veto.
                read_receipt() { R_OK=0; R_LINES=; R_RESOLVED=; R_VERSION=; }
                RELEASE=0.1.0
                check_foreign
            "#,
            ),
            (
                "status_receipt",
                r#"
                fixture
                denied=$RECEIPT
                do_status
            "#,
            ),
        ],
    );

    let undo = case(&units, "undo_receipt");
    assert_eq!(undo.code, 0, "{undo:?}");
    assert!(!undo.has_out_line("entered undo journal"), "{undo:?}");
    let denied_new = case(&units, "undo_new_entry");
    assert_eq!(denied_new.code, 0, "{denied_new:?}");
    assert!(
        denied_new.has_out_line("denied new entry retained"),
        "{denied_new:?}"
    );
    let denied_old = case(&units, "undo_old_entry");
    assert_eq!(denied_old.code, 0, "{denied_old:?}");
    assert!(
        denied_old.has_out_line("denied old entry retained"),
        "{denied_old:?}"
    );
    for name in ["stale_receipt", "stale_entry"] {
        let result = case(&units, name);
        assert_eq!(result.code, 0, "{result:?}");
        assert!(!result.out.contains("watane.new."), "{result:?}");
    }
    let evidence = case(&units, "stale_journal_evidence");
    assert_eq!(evidence.code, 0, "{evidence:?}");
    assert!(evidence.has_out_line("staging preserved"), "{evidence:?}");
    for name in ["foreign_receipt", "foreign_entry"] {
        let result = case(&units, name);
        assert_eq!(result.code, 8, "{result:?}");
        assert!(result.has_err_line("  ~/.local/bin/watane"), "{result:?}");
    }
    let status = case(&units, "status_receipt");
    assert_eq!(status.code, 7, "{status:?}");
    assert!(!status.out.contains("journal."), "{status:?}");
}

/// TECHNICAL 3.6.1, 3.6 step 4: a `new` line alone says the path did not exist when the killed run
/// began, not that the swap moved it in; only a `moved` line lets the undo take the entry out, so a
/// file the person put there since stays. Mutant: delete the `in_list "$J_MOVED" "$ub_p" || continue`
/// line of the `new` loop of `undo_swap`.
#[test]
fn undo_takes_a_new_entry_out_only_when_the_journal_says_it_moved() {
    let prelude = r#"
        check_home
        set_entries
        bin=$HOME/.local/bin/watane
        pid=99999999
        mkdir -p "$SHAREW" "${bin%/*}"
        printf 'watane-receipt 1\nversion 0.1.0\npath %s\nresolved .local/bin %s/.local/bin\nresolved .local/share/watane %s/.local/share/watane\nresolved .local/share/watane-dev %s/.local/share/watane-dev\nresolved Applications %s/Applications\n' "$bin" "$HOME_R" "$HOME_R" "$HOME_R" "$HOME_R" >"$RECEIPT.new.$pid"
        : >"$bin"
    "#;
    // each case in a world of its own: the undo retires the files the next case needs
    let run = |case: (&str, &str)| Fx::new().units(prelude, &[], &[case]).remove(0);
    let moved = run((
        "moved",
        r#"printf 'new %s\nmoved %s\n' "$bin" "$bin" >"$SHAREW/journal.$pid"
                undo_swap "$pid"; test -f "$bin" || echo gone"#,
    ));
    let not_moved = run((
        "not_moved",
        r#"printf 'new %s\n' "$bin" >"$SHAREW/journal.$pid"
                undo_swap "$pid"; test -f "$bin" && echo kept"#,
    ));
    assert!(moved.has_out_line("gone"), "{moved:?}");
    assert!(not_moved.has_out_line("kept"), "{not_moved:?}");
}
