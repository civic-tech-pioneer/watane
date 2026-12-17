(component
  (type $poll-interface
    (instance
      (export "pollable" (type (sub resource)))
      (type $borrow (borrow 0))
      (type $block (func (param "self" $borrow)))
      (export "[method]pollable.block" (func (type $block)))
      (type $poll-func (func (param "in" (list $borrow)) (result (list u32))))
      (export "poll" (func (type $poll-func)))))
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
  (alias export $poll "poll" (func $poll-func))
  (alias export $clock "subscribe-duration" (func $subscribe))
  (core module $memory-module
    (memory (export "memory") 1)
    (global $next (mut i32) (i32.const 1024))
    (func (export "realloc") (param i32 i32 i32 i32) (result i32)
      (local $old i32)
      global.get $next
      local.tee $old
      local.get 3
      i32.add
      global.set $next
      local.get $old))
  (core instance $memory-instance (instantiate $memory-module))
  (alias core export $memory-instance "memory" (core memory $memory))
  (alias core export $memory-instance "realloc" (core func $realloc))
  (core func $lower-poll (canon lower (func $poll-func) (memory $memory) (realloc $realloc)))
  (core func $lower-subscribe (canon lower (func $subscribe)))
  (core module $module
    (import "mem" "memory" (memory 1))
    (import "clock" "subscribe" (func $subscribe (param i64) (result i32)))
    (import "poll" "poll" (func $poll (param i32 i32 i32)))
    (func (export "nap") (result i32)
      (local $pollable i32)
      i64.const 3600000000000
      call $subscribe
      local.set $pollable
      i32.const 8
      local.get $pollable
      i32.store
      i32.const 8
      i32.const 1
      i32.const 16
      call $poll
      i32.const 1)
    (func (export "quick") (result i32) i32.const 42))
  (core instance $core (instantiate $module
    (with "mem" (instance (export "memory" (memory $memory))))
    (with "clock" (instance (export "subscribe" (func $lower-subscribe))))
    (with "poll" (instance (export "poll" (func $lower-poll))))))
  (alias core export $core "nap" (core func $nap))
  (alias core export $core "quick" (core func $quick))
  (type $answer (func (result u32)))
  (func $nap-lift (type $answer) (canon lift (core func $nap)))
  (func $quick-lift (type $answer) (canon lift (core func $quick)))
  (instance $api
    (export "nap" (func $nap-lift))
    (export "quick" (func $quick-lift)))
  (export "mods:adv-s574-sync-poll/api@0.1.0" (instance $api)))
