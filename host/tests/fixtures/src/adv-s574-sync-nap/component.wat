(component
  (type $poll-interface
    (instance
      (export "pollable" (type (sub resource)))
      (type $borrow (borrow 0))
      (type $block (func (param "self" $borrow)))
      (export "[method]pollable.block" (func (type $block)))))
  (import "wasi:io/poll@0.2.12" (instance $poll (type $poll-interface)))
  (alias export $poll "pollable" (type $pollable))
  (type $clock-interface
    (instance
      (alias outer 1 $pollable (type $p))
      (export "pollable" (type (eq $p)))
      (type $duration u64)
      (export "duration" (type (eq $duration)))
      (type $subscribe (func (param "when" $duration) (result (own $p))))
      (export "subscribe-duration" (func (type $subscribe)))))
  (import "wasi:clocks/monotonic-clock@0.2.0" (instance $clock (type $clock-interface)))
  (alias export $poll "[method]pollable.block" (func $block))
  (alias export $clock "subscribe-duration" (func $subscribe))
  (core func $lower-block (canon lower (func $block)))
  (core func $lower-subscribe (canon lower (func $subscribe)))
  (core module $module
    (import "clock" "subscribe" (func $subscribe (param i64) (result i32)))
    (import "poll" "block" (func $block (param i32)))
    (func (export "nap") (result i32)
      i64.const 3600000000000
      call $subscribe
      call $block
      i32.const 1)
    (func (export "quick") (result i32) i32.const 42))
  (core instance $core (instantiate $module
    (with "clock" (instance (export "subscribe" (func $lower-subscribe))))
    (with "poll" (instance (export "block" (func $lower-block))))))
  (alias core export $core "nap" (core func $nap))
  (alias core export $core "quick" (core func $quick))
  (type $answer (func (result u32)))
  (func $nap-lift (type $answer) (canon lift (core func $nap)))
  (func $quick-lift (type $answer) (canon lift (core func $quick)))
  (instance $api
    (export "nap" (func $nap-lift))
    (export "quick" (func $quick-lift)))
  (export "mods:adv-s574-sync-nap/api@0.1.0" (instance $api)))
