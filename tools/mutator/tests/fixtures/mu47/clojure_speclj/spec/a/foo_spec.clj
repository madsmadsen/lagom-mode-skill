(ns a.foo-spec
  (:require [speclj.core :refer :all]
            [a.foo :as foo]))

(describe "foo"
  (it "lt"
    (should (foo/lt 1 2))
    (should-not (foo/lt 1 1))))
