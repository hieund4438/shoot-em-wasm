//! Guns, armor and the kit, what they cost, and how money is spent and earned.

use super::*;

pub struct Arm {
    pub gun: Gun,
    /// Which of `io::GUNS` it looks and sounds like, or the knife's number after those.
    pub model: usize,
    pub price: u32,
    /// Radians the barrel climbs per shot.
    pub kick: f32,
    /// Running speed with it.
    pub pace: f32,
}

const fn arm(gun: Gun, model: usize, price: u32, kick: f32, pace: f32) -> Arm {
    Arm { gun, model, price, kick, pace }
}

/// The first one is free, and nobody ever loses the last one.
pub const ARMS: [Arm; 9] = [
    arm(gun("Glock 17", 22.0, 1, 10, 17, 120, 0.007, 50.0), 0, 0, 0.011, 1.0),
    arm(gun("Desert Eagle", 48.0, 1, 18, 7, 130, 0.006, 60.0), 1, 700, 0.036, 0.97),
    arm(gun("Uzi", 20.0, 1, 5, 32, 130, 0.020, 38.0), 2, 1000, 0.011, 1.0),
    arm(gun("Remington 870", 15.0, 9, 50, 6, 170, 0.055, 24.0), 4, 1300, 0.040, 0.92),
    arm(gun("MP5", 25.0, 1, 5, 30, 140, 0.011, 48.0), 3, 1500, 0.010, 0.98),
    arm(gun("AK-47", 36.0, 1, 6, 30, 145, 0.006, 80.0), 5, 2700, 0.017, 0.90),
    arm(gun("M4A1", 31.0, 1, 5, 30, 150, 0.005, 80.0), 6, 2900, 0.013, 0.91),
    arm(gun("SCAR-H", 55.0, 1, 9, 20, 160, 0.003, 90.0), 9, 3900, 0.024, 0.87),
    arm(gun("Knife", knife::CUT * 100.0, 1, knife::GAP, 0, 0, 0.0, knife::REACH), knife::MODEL, 0, 0.0, knife::PACE),
];
/// Index in [`ARMS`].
pub const KNIFE: usize = ARMS.len() - 1;

/// Where a gun from [`ARMS`] is carried.
pub(super) fn slot_for(arm: usize) -> Slot {
    if arm < 2 { Slot::Side } else { Slot::Main }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Item {
    Arm(usize),
    Armor,
    Kit,
}

/// Everything in the shop.
pub const SHOP: [Item; 9] = [
    Item::Arm(1), Item::Arm(2), Item::Arm(3), Item::Arm(4), Item::Arm(5), Item::Arm(6), Item::Arm(7),
    Item::Armor, Item::Kit,
];

impl Item {
    pub fn name(self) -> &'static str {
        match self {
            Item::Arm(a) => ARMS[a].gun.name,
            Item::Armor => "Body armor",
            Item::Kit => "Defuse kit",
        }
    }

    pub fn price(self) -> u32 {
        match self {
            Item::Arm(a) => ARMS[a].price,
            Item::Armor => 650,
            Item::Kit => 400,
        }
    }
}

impl Raid {
    /// Whether unit `i` may and can buy this now.
    pub fn can_buy(&self, i: usize, item: Item) -> bool {
        let u = &self.units[i];
        let useful = match item {
            Item::Arm(a) => u.gun(slot_for(a)).is_none_or(|g| g.arm != a),
            Item::Armor => u.armor < 100.0,
            Item::Kit => !u.kit && !self.attacking(i),
        };
        self.stage == Stage::Buy && useful && u.money >= item.price()
    }

    pub fn buy(&mut self, i: usize, item: Item) -> bool {
        if !self.can_buy(i, item) {
            return false;
        }
        let u = &mut self.units[i];
        u.money -= item.price();
        match item {
            Item::Arm(a) => u.take(a),
            Item::Armor => u.armor = 100.0,
            Item::Kit => u.kit = true,
        }
        true
    }

    /// Everybody is done shopping.
    pub fn ready(&mut self) {
        if self.stage == Stage::Buy {
            self.left = 1;
        }
    }

    pub(super) fn shop_for(&mut self, i: usize) {
        let money = self.units[i].money;
        let old = self.units[i].gun(self.units[i].best()).map_or(0, |g| g.arm);
        if old < 5 {
            // The dearest gun that leaves something for armor, or now and then a cheaper one.
            let spare = money.saturating_sub(if money > 3000 { 650 } else { 0 });
            let can: Vec<usize> = (1..KNIFE).filter(|&a| ARMS[a].price <= spare).collect();
            if let Some(&best) = can.last() {
                let pick = if self.rng.unit() < 0.6 { best } else { can[can.len() - 1 - self.rng.below(can.len().min(3))] };
                // Early on, saving for a rifle can be the better plan.
                if pick > old && (pick >= 4 || self.rng.unit() < 0.5) {
                    self.buy(i, Item::Arm(pick));
                }
            }
        }
        self.buy(i, Item::Armor);
        if self.units[i].money > 1000 {
            self.buy(i, Item::Kit);
        }
    }

    pub(super) fn pay(&mut self, i: usize, sum: u32) {
        let u = &mut self.units[i];
        u.money = (u.money + sum).min(MOST);
    }
}
