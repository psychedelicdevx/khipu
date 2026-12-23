import subprocess, sys

HEAD = """(set-logic QF_BVFP)
(define-fun up () RoundingMode roundNearestTiesToEven)
(define-fun toint ((v (_ FloatingPoint 11 53))) (_ BitVec 64)
  (ite (fp.isNaN v) #x0000000000000000
  (ite (fp.geq v ((_ to_fp 11 53) up 9223372036854775808.0)) #x7fffffffffffffff
  (ite (fp.lt v ((_ to_fp 11 53) up (- 9223372036854775808.0))) #x8000000000000000
  ((_ fp.to_sbv 64) RTZ v)))))
(define-fun tofloat ((v (_ BitVec 64))) (_ FloatingPoint 11 53) ((_ to_fp 11 53) up v))
(define-fun zero () (_ FloatingPoint 11 53) (_ +zero 11 53))
(define-fun limit () (_ FloatingPoint 11 53) ((_ to_fp 11 53) up 9007199254740992.0))
(declare-const x (_ FloatingPoint 11 53)) (declare-const y (_ FloatingPoint 11 53))
(declare-const a (_ FloatingPoint 11 53)) (declare-const b (_ FloatingPoint 11 53))
(declare-const n (_ BitVec 64)) (declare-const len (_ BitVec 64))
(define-fun whole ((v (_ FloatingPoint 11 53))) Bool (fp.eq v (fp.roundToIntegral RTZ v)))
(define-fun small ((v (_ FloatingPoint 11 53))) Bool (and (whole v) (fp.lt (fp.abs v) limit)))
"""
CLAIMS = {
    "a constant 7 is whole, small and not zero": "(not (and (small ((_ to_fp 11 53) up 7.0)) (not (fp.eq ((_ to_fp 11 53) up 7.0) zero))))",
    "a counter read as a float is whole": "(not (whole (tofloat n)))",
    "a counter from 0 read as a float is not negative": "(and (bvsge n #x0000000000000000) (not (fp.geq (tofloat n) zero)))",
    "float and integer range checks agree for lengths under 2^53": "(and (bvult len #x0020000000000000) (not (= (and (whole (tofloat n)) (fp.geq (tofloat n) zero) (fp.lt (tofloat n) (tofloat len))) (bvult n len))))",
    "a counter in range survives the trip through a float": "(and (bvult n #x0020000000000000) (not (= n (toint (tofloat n)))))",
    "the sign of a remainder: copysign from x equals copysign from the remainder unless it is 0": "(and (small x) (let ((r (bvsrem (toint x) #x0000000000000007))) (and (not (= r #x0000000000000000)) (not (= (fp.isNegative (tofloat r)) (fp.isNegative x))))))",
    "x * x + y * y is the same for either order of the sum": "(not (= (fp.add up (fp.mul up x x) (fp.mul up y y)) (fp.add up (fp.mul up y y) (fp.mul up x x))))",
    "2 * x * y is the same as (x + x) * y": "(not (= (fp.mul up (fp.mul up ((_ to_fp 11 53) up 2.0) x) y) (fp.mul up (fp.add up x x) y)))",
    "a + b + 1 may be a + (b + 1)": "(not (= (fp.add up (fp.add up a b) ((_ to_fp 11 53) up 1.0)) (fp.add up a (fp.add up b ((_ to_fp 11 53) up 1.0)))))",
    "a fused multiply-add equals the two steps": "(not (= (fp.fma up x y a) (fp.add up (fp.mul up x y) a)))",
}
seconds = int(sys.argv[1]) if len(sys.argv) > 1 else 60
for claim, negated in CLAIMS.items():
    run = subprocess.run(["z3", "-in", "-st", f"-T:{seconds}"], input=f"{HEAD}(assert {negated})\n(check-sat)\n", capture_output=True, text=True).stdout
    took = next((line.split()[-1].strip(")") for line in run.splitlines() if ":total-time" in line), "-")
    print({"unsat": "proved", "sat": "refuted", "timeout": "no answer"}.get(run.split()[0], run[:200]), took, claim, flush=True)
