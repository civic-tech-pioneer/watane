#!/bin/sh
set -eu
cd "$(dirname "$0")"
for name in s596-kernel s596-link-provider s596-link-kernel s592-detached-subscriber adv-s592-order s592-detached-manager s588-dual regress-s525-stall-gateway regress-s525-slow-client s525-gateway s525-client s524-observer s524-maker adv-s524-drop-spin adv-s524-spin s524-sink s524-holder s524-mismatch regress-s466-sync-outlet regress-s466-sync-outlet-next regress-s466-sync-sub regress-s466-bad-sync-sub s466-source s466-sync-source s466-listener adv-s502-src adv-s502-sub regress-s502-ear regress-s502-relay adv-s502-slow s404-a s404-b s404-c s404-d counter echo hog shelf recs scope-shelf scope-recs env-shelf beacon follow loop-a loop-b cyc-a cyc-b menu item-a item-b item-c item-bad item-back item-loud item-ear shelf-other manager latch relay relay-front advo advo-front s574-host-info keys followed-reader-holder followed-reader-bystand folder-holder folder-holder-v2 folder-bystander signer-holder signer-bystander signer-caller signer-item tool toolc tool-plus tool-manage toolbox toolbox-front s578-caller async-provider async-page async-bad-refusal async-limits adv-sink adv-src adv-sink-big adv-src-big adv-src-twice adv-nap adv-lie-sink rec-prov rec-page bytes-prov bytes-page gate-order async-provider-sync async-provider-sync-next s448-provider s448-client claude claude-front s448-toolbox s448-agent s580-skill s448-signer s448-foreign s448-tool-fence s574-legacy-sink-update adv-s574-sync-nap adv-s574-sync-poll adv448p adv448c accounts-v2 wf-provider wf-middle wf-x wf-y wf-w-initial wf-m-initial wf-m-final s452-offers s452-listener s452-evil s452-bad-type adv-s452-big adv-s452-empty adv-s452-emptb adv-s452-tvic adv-s452-tsua adv-s452-tsub adv-s452-tsuc s452-kernel; do
  # One target folder for all fixtures, so their shared dependencies build once: under the
  # shared target directory when set, else a git-ignored one here.
  target="${CARGO_TARGET_DIR:+$CARGO_TARGET_DIR/host-fixtures}"
  target="${target:-target}"
  [ "$name" != s466-sync-source ] || target="$target/s466-sync"
  if [ "$name" = async-provider-sync ] || [ "$name" = async-provider-sync-next ] || [ "$name" = adv-s574-sync-nap ] || [ "$name" = adv-s574-sync-poll ] || [ "$name" = s574-legacy-sink-update ]; then
    cargo run --target-dir "$target" --locked --release --manifest-path src/wat-builder/Cargo.toml -- \
      "src/$name/component.wat" "mods/$name/logic.wasm"
    continue
  fi
  if [ "$name" = wf-provider ]; then
    sh ./build-wf-provider.sh "$target"
    continue
  fi
  [ -f "src/$name/Cargo.toml" ] || continue
  guest_target=wasm32-wasip2
  case "$name" in s596-kernel|s596-link-provider|s596-link-kernel|s592-detached-subscriber|adv-s592-order|s592-detached-manager|s578-caller|s574-host-info|advo|advo-front|relay|relay-front|toolbox|toolbox-front|toolc|signer-caller|regress-s466-sync-outlet|regress-s466-sync-outlet-next|regress-s466-sync-sub|regress-s466-bad-sync-sub|beacon|follow|menu|item-a|item-b|item-c|item-back|item-loud|signer-item|item-bad|item-ear|loop-a|loop-b|signer-holder|signer-bystander|manager|tool-manage|counter|recs|shelf|scope-recs|scope-shelf|env-shelf|latch|keys|folder-holder|folder-bystander|followed-reader-holder|echo|tool|tool-plus|item-a|item-b|item-c|s448-tool-fence|regress-s525-stall-gateway|regress-s525-slow-client|s525-gateway|s525-client|s524-observer|s524-maker|adv-s524-drop-spin|adv-s524-spin|s524-sink|s524-holder|s524-mismatch|s466-source|s466-sync-source|s466-listener|adv-s502-src|adv-s502-sub|regress-s502-ear|regress-s502-relay|adv-s502-slow|async-provider|async-page|adv-sink|adv-src|adv-sink-big|adv-src-big|adv-src-twice|adv-lie-sink|rec-prov|rec-page|bytes-prov|bytes-page|s448-provider|s448-client|claude|claude-front|s448-toolbox|s448-agent|s448-signer|s448-foreign|adv448p|adv448c|accounts-v2|wf-provider|wf-middle|wf-x|wf-y|wf-w-initial|wf-m-initial|wf-m-final|s452-offers|s452-listener|s452-evil|s452-bad-type|adv-s452-big|adv-s452-empty|adv-s452-emptb|adv-s452-tvic|adv-s452-tsua|adv-s452-tsub|adv-s452-tsuc|s452-kernel|s588-dual) guest_target=wasm32-wasip3 ;; esac
  cargo build --target-dir "$target" --locked --release --target "$guest_target" --manifest-path "src/$name/Cargo.toml"
  case "$name" in
    regress-s525-stall-gateway) binary=s525_gateway ;;
    regress-s525-slow-client) binary=s525_client ;;
    s466-sync-source) binary=s466_source ;;
    *) binary=$(printf "%s" "$name" | tr - _) ;;
  esac
  cp "$target/$guest_target/release/$binary.wasm" "mods/$name/logic.wasm"
done
