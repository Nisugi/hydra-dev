@echo off
rem Cargo on the first twelve cores only, below normal priority: every
rem build from every session shares those twelve, and a Hydra being played
rem keeps the other twelve. Use in place of cargo: cargo-half test -p hydra
start /b /wait /affinity FFF /belownormal cargo %*
rem start's own result is nothing: cargo's is passed on, so a build that
rem fails is seen to by whatever ran this.
exit /b %errorlevel%
