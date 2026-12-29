;; Tints the luma towards brown.
;; Host interface 1.0: export memory, alloc(len) -> ptr, apply(ptr, width, height).
(module
  (memory (export "memory") 1)

  ;; Reserves len bytes after the first page, growing memory as needed.
  (func (export "alloc") (param $len i32) (result i32)
    (local $pages i32)
    (local.set $pages (i32.add (i32.div_u (local.get $len) (i32.const 65536)) (i32.const 1)))
    (if (i32.eq (memory.grow (local.get $pages)) (i32.const -1))
      (then unreachable))
    (i32.const 65536))

  (func (export "apply") (param $ptr i32) (param $w i32) (param $h i32)
    (local $end i32)
    (local $v i32)
    (local.set $end (i32.add (local.get $ptr)
      (i32.mul (i32.mul (local.get $w) (local.get $h)) (i32.const 4))))
    (block $done
      (loop $next
        (br_if $done (i32.ge_u (local.get $ptr) (local.get $end)))
        (local.set $v (i32.shr_u
          (i32.add
            (i32.add
              (i32.mul (i32.load8_u (local.get $ptr)) (i32.const 77))
              (i32.mul (i32.load8_u offset=1 (local.get $ptr)) (i32.const 150)))
            (i32.mul (i32.load8_u offset=2 (local.get $ptr)) (i32.const 29)))
          (i32.const 8)))
        (i32.store8 offset=0 (local.get $ptr) (select (i32.const 255) (i32.add (i32.shr_u (i32.mul (local.get $v) (i32.const 256)) (i32.const 8)) (i32.const 32)) (i32.gt_u (i32.add (i32.shr_u (i32.mul (local.get $v) (i32.const 256)) (i32.const 8)) (i32.const 32)) (i32.const 255))))
        (i32.store8 offset=1 (local.get $ptr) (select (i32.const 255) (i32.add (i32.shr_u (i32.mul (local.get $v) (i32.const 256)) (i32.const 8)) (i32.const 8)) (i32.gt_u (i32.add (i32.shr_u (i32.mul (local.get $v) (i32.const 256)) (i32.const 8)) (i32.const 8)) (i32.const 255))))
        (i32.store8 offset=2 (local.get $ptr) (i32.add (i32.shr_u (i32.mul (local.get $v) (i32.const 200)) (i32.const 8)) (i32.const 0)))
        (local.set $ptr (i32.add (local.get $ptr) (i32.const 4)))
        (br $next)))))
