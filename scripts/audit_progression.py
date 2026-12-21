#!/usr/bin/env python3
"""Model ordinary wins per zone, without assuming that the party survives unaided.

Run with tools/.venv/bin/python scripts/audit_progression.py OUTPUT_DIR.
The three budgets and join checkpoints are hypothetical. Prices
are spending targets (a negative net means a shortfall). Sales are expected
values before inventory limits. Each level gained refills HP and MP.
"""
import argparse
import csv
from functools import cache
from math import ceil
from pathlib import Path
from random import Random
from statistics import mean

import yaml

DATA = Path(__file__).resolve().parents[1] / "assets/scenarios/rusted_kingdoms/data"
ROUTES = {"short": 8, "ordinary": 32, "grind": 64}
JOIN = {"aric": 1, "elise": 1, "reiya": 2, "jep": 4, "kael": 6}
RUNS = 100


def read(name):
    return yaml.safe_load((DATA / name).read_text())


party = {p["id"]: p for p in read("party.yaml")["party"]}
classes = {p["id"]: read(f"classes/{p['class']}.yaml") for p in party.values()}
items = {item["id"]: item for path in (DATA / "items").glob("*.yaml")
         if path.stem != "field_use" for item in yaml.safe_load(path.read_text())}
recipes = {i["id"] for recipe in read("recipe/all_recipe.yaml")
           for i in recipe["inputs"].get("items", [])}
enemies = {e["id"]: e for path in (DATA / "enemies").glob("enemies_rank_*.yaml")
           for e in yaml.safe_load_all(path.read_text())}
balance = read("balance.yaml")["battle"]
zones = [read(f"encount/zone_{i:02}_{name}.yaml") for i, name in enumerate((
    "starting_forest", "open_plains", "marshland", "ancient_ruins_01_gate",
    "mountain_foothills_01", "mountain_pass_01", "sunken_cave", "corrupted_forest",
    "volcanic_region", "final_stronghold"), 1)]
bosses = [enemies[z["boss"]["id"]] for path in sorted((DATA / "encount").glob("zone_*.yaml"))
          if (z := yaml.safe_load(path.read_text())).get("boss")]


def weighted(rows, value):
    return sum(r["weight"] * value(r) for r in rows) / sum(r["weight"] for r in rows)


def rewards(enemy):
    drops = enemy.get("drops", {})
    loot = [r["pool"] for r in drops.get("loot", [])]

    def price(row):
        return items[row["item"]].get("sell_price") or 0

    gold = enemy.get("gp", enemy["exp"] * balance["gp_per_exp_percent"] // 100)
    intact = 1 if enemy.get("boss") else 1 - balance["mc_break_percent"] / 100
    cores = sum((items["mc_" + c["size"].lower()]["exchange_rate"] or 0) * c["qty"]
                for c in drops.get("mc", []))
    return (enemy["exp"], gold, sum(weighted(pool, price) for pool in loot),
            sum(weighted(pool, lambda r: price(r) if r["item"] in recipes else 0)
                for pool in loot), intact * cores)


@cache
def formation(ids):
    return tuple(map(sum, zip(*(rewards(enemies[i]) for i in ids))))


@cache
def threshold(member, level):
    c = classes[member]
    return int(c["exp_base"] * level ** c["exp_factor"])


@cache
def stats(member, level, steel=False):
    p = party[member]
    result = p["stats"].copy()
    for key, cycle in classes[member]["stat_growth"].items():
        result[key] += sum(cycle[i % len(cycle)] for i in range(1, level))
    equipment = p["equipped"].copy()
    if steel and member == "aric":
        equipment["weapon"] = "steel_sword"
    for item in equipment.values():
        if item:
            for key, value in items[item].get("stats", {}).items():
                if key in result:
                    result[key] += value
    return result


def attack(atk, dex, defense, opposing_dex, back=False):
    hit = min(.95, max(.05, .7 + .02 * (dex - opposing_dex)))
    crit = min(.25, .02 * dex)
    damage = max(1, (atk - defense) // (2 if back else 1))
    return hit, crit, damage


def physical_rounds(levels, boss, steel, rng):
    """Count rounds until lethal damage with no attrition, buffs or spells."""
    actors = [stats(member, level, steel) for member, level in levels.items()]
    attacks = [attack(s["str"], s["dex"], boss["def"], boss["dex"],
                      party[m]["row"] == "back") for m, s in zip(levels, actors)]
    hp = boss["hp"]
    rounds = 0
    while hp > 0:
        rounds += 1
        for hit, crit, amount in attacks:
            if rng.random() < hit:
                hp -= amount * 3 // 2 if rng.random() < crit else amount
                if hp <= 0:
                    break
    return rounds


def simulate(seed, count):
    rng = Random(seed)
    xp, levels, joined, refills = {}, {}, {}, {}
    gp = loot = cores = costs = missed = 0
    # Reconstruct the no-KO level from earned EXP plus the missed reward.
    for zone, boss in enumerate(bosses, 1):
        for member, start in JOIN.items():
            if start == zone:
                levels[member] = joined[member] = levels.get("aric", 1)
                xp[member] = threshold(member, levels[member]) if start > 1 else party[member]["exp"]
                refills[member] = 0
        rows = zones[zone - 1]["entries"] if zone <= 10 else []
        wins = rng.choices(rows, weights=[r["weight"] for r in rows], k=count) if rows else []
        if rows:
            costs += ceil(count / 8) * items["potion"]["buy_price"]
        if zone == 6:
            costs += items["steel_sword"]["buy_price"]
        for win in wins + [None]:
            if win is None:
                rounds = physical_rounds(levels, boss, zone >= 6, Random(1000 * seed + zone))
                shadow = levels["elise"]
                while threshold("elise", shadow + 1) <= xp["elise"] + missed:
                    shadow += 1
                yield dict(boss=boss["id"], **levels, physical_rounds=rounds,
                           direct_gp=gp, costs=costs, retain_net=gp-costs, loot=loot,
                           cores=cores, sell_net=gp+loot+cores-costs, elise_lost_exp=missed,
                           elise_level_gap=shadow-levels["elise"],
                           **{f"{m}_exp": v for m, v in xp.items()},
                           **{f"{m}_join": v for m, v in joined.items()},
                           **{f"{m}_refills": v for m, v in refills.items()})
            exp, gold, sale, _, exchange = (formation(tuple(win["formation"])) if win
                                           else rewards(boss))
            gp += gold
            loot += sale
            cores += exchange
            for member in levels:
                if member == "elise" and zone == 4 and win is None:
                    missed += exp
                    continue
                xp[member] += exp
                while xp[member] >= threshold(member, levels[member] + 1):
                    levels[member] += 1
                    refills[member] += 1


def progression():
    for route, count in ROUTES.items():
        for group in zip(*(simulate(seed, count) for seed in range(RUNS)), strict=True):
            result = dict(route=route, wins_per_zone=count, boss=group[0]["boss"])
            for key in group[0].keys() - {"boss"}:
                values = [row[key] for row in group]
                result[key] = round(mean(values), 2)
                if key in party:
                    result[key + "_range"] = f"{min(values)}-{max(values)}"
            yield result


def payouts():
    for zone in zones:
        def measure(i):
            return weighted(zone["entries"], lambda r: formation(tuple(r["formation"]))[i])
        yield dict(map=zone["id"], **{name: round(measure(i), 2) for i, name in
                   enumerate(("exp", "gp", "loot", "recipe_share_gp", "core_exchange"))})


def critical():
    for level, boss in zip((1, 22, 46), (bosses[0], bosses[4], bosses[-1])):
        for member, p in party.items():
            s = stats(member, level)
            back = p["row"] == "back"
            armor = stats(member, 1)["con"] - p["stats"]["con"]
            defense = armor + (s["con"] - armor) // balance["party_defense_con_divisor"]
            for name, atk, dex, guard, opposing in (
                    (member, s["str"], s["dex"], boss["def"], boss["dex"]),
                    (boss["id"], boss["atk"], boss["dex"], defense, s["dex"])):
                hit, crit, damage = attack(atk, dex, guard, opposing, back)
                expected = hit * (damage + crit * (damage * 3 // 2 - damage))
                yield dict(level=level, member=member, boss=boss["id"], attacker=name, dex=dex,
                           hit=round(hit, 3), crit=crit, expected_damage=round(expected, 3),
                           first=member if s["dex"] >= boss["dex"] else boss["id"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    for report in (progression, payouts, critical):
        rows = list(report())
        with (output / f"{report.__name__}.csv").open("w", newline="") as file:
            writer = csv.DictWriter(file, fieldnames=sorted(set().union(*rows)))
            writer.writeheader()
            writer.writerows(rows)
    print("Enemies at crit cap", sum(e["dex"] >= 13 for e in enemies.values()), "/", len(enemies))
