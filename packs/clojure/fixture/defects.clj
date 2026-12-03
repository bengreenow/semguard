(ns shop.defects
  (:require [clojure.edn :as edn]))

(set! *warn-on-reflection* false)

(defn parse-unsafe [s]
  (read-string s))

(defn parse-safe [s]
  (edn/read-string s))

(defn noisy-do [x]
  (let [y (+ x 1)]
    (do
      (inc y))))
