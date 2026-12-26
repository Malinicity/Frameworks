# OpenRPG design notes

## Combat: active time battle

- **Turn convention.** A turn is one actor's opportunity. Opening it advances that actor's
  ability system by one turn and recharges its energy, so a cooldown counts the actor's own
  opportunities, not the fight's.
- **Wait mode.** Gauges stop while a hero's menu is open and while an action plays.
- **Speed.** Each battler exports its own: heroes 60 (Nutsy) and 40 (Baloo), Bugcats 50,
  Wolf 30.
- **Enemies** take a random move that is ready, and pass when none is.

## Limits of this version

- A move is an ability and a row of the Moves table, and it resolves at once. An ability
  that waits for an animation is not covered.
- Each battler has its own inbox: the ability signals do not say which actor raised them.
- While an order is pending, its ability must not be started by any other path.
- A director that cannot settle an order stops the fight, which counts as lost.
- With gauges, the fight against the ghost knight can be won: two Arrow Storms that hit
  fell the Wolf before its turn. In the original's rounds it could not.

## Persistence

The original saves nothing; here F5 saves one slot (`user://openrpg.sav`) and F9 loads it.
Both are ignored while the game is busy. There are no menus and no autosave.

- **Saved.** The player's cell and facing, the fan's cell, the area's music, each prop's state,
  the bag, the quest journal, the dialogue memory and the player's ability system.
- **Not saved.** The child and its patrol, a walking route under way and other passing flags.
- **Loading** reloads the scene and applies the save in place of the opening, because a quest
  journal refuses a record older than a reward it has already paid.
