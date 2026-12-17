(component
  (type $function (func (result u32)))
  (core module $module
    (func (export "f") (result i32) i32.const 0))
  (core instance $core (instantiate $module))
  (alias core export $core "f" (core func $f))
  (func $zero (type $function) (canon lift (core func $f)))
  (instance $api
    (export "bytes-two" (func $zero))
    (export "bytes-hold" (func $zero))
    (export "future-hold" (func $zero))
    (export "cancelled-count" (func $zero))
    (export "probe-return-refusal" (func $zero))
    (export "probe-recover" (func $zero))
    (export "probe-flags" (func $zero)))
  (export "mods:async-provider/api@0.1.1" (instance $api))
  ;; S574 r1 C3: a compiled 0.1.0 host sink export, alone: the WIT stays clean.
  (instance $sink)
  (export "watane:host/stream-sink@0.1.0" (instance $sink))
)
