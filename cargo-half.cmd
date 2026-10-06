@echo off
rem Cargo on the first twelve cores only, below normal priority: every
rem build from every session shares those twelve, and a Hydra being played
rem keeps the other twelve. Use in place of cargo: cargo-half test -p hydra
start /b /wait /affinity FFF /belownormal cargo %*
