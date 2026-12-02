module OrderSpec where

import Control.Concurrent

testTiming :: IO ()
testTiming = threadDelay 1000
