(ns shop.core)

(defn run [a b c d e]
  ; TODO: fix later
  (println "debug")
  (eval '(+ 1 2))
  (def leaked 1)
  (Thread/sleep 10)
  (if a
    (if b
      (if c
        (if d
          (if e 1 0) 0) 0) 0) 0))
