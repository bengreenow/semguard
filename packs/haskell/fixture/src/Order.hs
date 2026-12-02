module Order where

import Debug.Trace
import System.IO.Unsafe

-- Previously, this returned a Double.
process :: [Int] -> Int
process xs =
  let first = head xs
      traced = trace "step" first
      magic = unsafePerformIO (pure traced)
  in magic

unfinished :: Int -> Int
unfinished _ = undefined

logItem :: String -> IO ()
logItem s = putStrLn s

deep :: Bool -> Bool -> Bool -> Bool -> Bool -> Int
deep a b c d e =
  if a
    then case b of
      True ->
        if c
          then case d of
            True -> if e then 1 else 2
            False -> 3
          else 4
      False -> 5
    else 6

clean :: [Int] -> Maybe Int
clean [] = Nothing
clean (x : _) = Just x
