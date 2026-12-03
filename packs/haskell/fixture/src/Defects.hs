module Defects where

badPartial :: [Int] -> Int
badPartial xs = maximum xs + read "42"

badLazyIo :: FilePath -> IO String
badLazyIo p = readFile p

badFoldl :: [Int] -> Int
badFoldl = foldl (+) 0

badStringSig :: String -> String
badStringSig s = s

instance Eq Bool where
  _ == _ = True

data LocalType = LocalType

instance Show LocalType where
  show LocalType = "LocalType"
