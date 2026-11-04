CREATE TABLE hunts (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        instance TEXT NOT NULL,
        character TEXT NOT NULL,
        started_at INTEGER NOT NULL,
        ended_at INTEGER
    );
CREATE INDEX hunts_who ON hunts(instance, character, id);
CREATE TABLE creatures (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        hunt_id INTEGER NOT NULL REFERENCES hunts(id),
        exist_id INTEGER,
        noun TEXT,
        name TEXT,
        first_seen INTEGER,
        last_seen INTEGER,
        killed_at INTEGER,
        killed_by_attack_id INTEGER,
        kill_credit TEXT
    );
CREATE INDEX creatures_hunt ON creatures(hunt_id);
CREATE INDEX creatures_exist ON creatures(exist_id);
CREATE TABLE attacks (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        hunt_id INTEGER NOT NULL REFERENCES hunts(id),
        seq INTEGER NOT NULL,
        occurred_at INTEGER NOT NULL,
        name TEXT NOT NULL,
        parent TEXT,
        parent_weapon TEXT,
        root_attack_id INTEGER,
        parent_attack_id INTEGER,
        parent_confidence TEXT,
        via TEXT,
        creature_id INTEGER REFERENCES creatures(id),
        target_kind TEXT NOT NULL,
        attacker TEXT,
        attacker_exist_id INTEGER,
        weapon TEXT,
        outcome TEXT,
        outcomes_all TEXT,
        aimed INTEGER NOT NULL DEFAULT 0,
        ambush INTEGER NOT NULL DEFAULT 0,
        attack_kind TEXT,
        inbound INTEGER NOT NULL DEFAULT 0,
        orphan INTEGER NOT NULL DEFAULT 0,
        foreign_caster INTEGER NOT NULL DEFAULT 0,
        unowned INTEGER NOT NULL DEFAULT 0,
        ours INTEGER NOT NULL DEFAULT 0,
        chunk_seq INTEGER,
        redirected_from TEXT
    );
CREATE INDEX attacks_hunt ON attacks(hunt_id, seq);
CREATE INDEX attacks_creature ON attacks(creature_id);
CREATE INDEX attacks_name ON attacks(hunt_id, name);
CREATE INDEX attacks_root ON attacks(root_attack_id);
CREATE TABLE resolutions (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        attack_id INTEGER NOT NULL REFERENCES attacks(id),
        flare_id INTEGER,
        seq INTEGER NOT NULL,
        type TEXT NOT NULL,
        attacker_stat INTEGER,
        defender_stat INTEGER,
        modifier INTEGER,
        roll INTEGER,
        bonus INTEGER,
        penalty INTEGER,
        result INTEGER,
        total REAL
    );
CREATE INDEX resolutions_attack ON resolutions(attack_id);
CREATE TABLE flares (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        attack_id INTEGER NOT NULL REFERENCES attacks(id),
        seq INTEGER NOT NULL,
        name TEXT NOT NULL,
        damaging INTEGER NOT NULL DEFAULT 0,
        creature_id INTEGER REFERENCES creatures(id),
        weapon TEXT,
        outcome TEXT,
        ours INTEGER NOT NULL DEFAULT 0,
        eligible INTEGER
    );
CREATE INDEX flares_attack ON flares(attack_id);
CREATE INDEX flares_name ON flares(name);
CREATE TABLE hits (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        attack_id INTEGER NOT NULL REFERENCES attacks(id),
        flare_id INTEGER,
        hunt_id INTEGER NOT NULL REFERENCES hunts(id),
        creature_id INTEGER REFERENCES creatures(id),
        seq INTEGER NOT NULL,
        damage INTEGER NOT NULL,
        location TEXT,
        body_part TEXT,
        crit_type TEXT,
        crit_rank INTEGER,
        wound_rank INTEGER,
        fatal INTEGER NOT NULL DEFAULT 0,
        amputated INTEGER NOT NULL DEFAULT 0,
        secondary_location TEXT,
        secondary_rank INTEGER,
        line_seq INTEGER
    );
CREATE INDEX hits_attack ON hits(attack_id);
CREATE INDEX hits_creature ON hits(hunt_id, creature_id);
CREATE INDEX hits_creature_only ON hits(creature_id);
CREATE INDEX hits_flare ON hits(flare_id);
CREATE TABLE statuses (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        hunt_id INTEGER NOT NULL REFERENCES hunts(id),
        creature_id INTEGER REFERENCES creatures(id),
        subject TEXT,
        attack_id INTEGER,
        flare_id INTEGER,
        occurred_at INTEGER NOT NULL,
        kind TEXT NOT NULL,
        status TEXT,
        action TEXT,
        value INTEGER,
        spell INTEGER,
        spell_name TEXT,
        cause TEXT,
        source TEXT
    );
CREATE INDEX statuses_creature ON statuses(hunt_id, creature_id);
CREATE INDEX statuses_attack ON statuses(attack_id);
