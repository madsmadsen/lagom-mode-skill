(ns a.other-spec
  (:require [speclj.core :refer :all]
            [a.foo :as foo]))

(describe "other spec"
  (it "eq equal"
    (should (foo/eq 1 1)))
  (it "eq different"
    (should-not (foo/eq 1 2))))
