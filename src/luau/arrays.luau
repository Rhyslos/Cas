---------------------------------------------------------------------------------------------
-- Arrays
--
-- An array is a Luau table. Most arrays only ever use positions (keys 0, 1, 2…): they're kept
-- as a plain, fast Luau list, item 0 at [1]. An array switches to the fuller form the first
-- time it needs to: when it gets a key that isn't the next position, or when an item is
-- removed from anywhere but the end (keys never change by themselves, so that leaves a gap a
-- plain list can't hold). The switch happens in place, in the same table, so everything
-- holding the array sees it. The fuller form keeps:
--
--   ks     every key, in the order added; a removed key leaves HOLE behind until tidied
--   vs     each key's item
--   at     each key's place in ks
--   n      how many items there are
--   top    the next whole-number key `add` gives: one more than the largest, or 0
--   holes  how many HOLEs ks has
--
-- An item that is nothing is kept as NONE, so it still has its key. A destroyed module is taken
-- out of every array holding it, as `remove` would (the other items keep their keys), and a
-- grid square holding it holds nothing. A module can be a key too (0.22): its item goes when
-- it's destroyed, the same way. So that destroying one never looks through every array, each
-- module that goes into an array or grid, as an item or a key, notes which ones hold it
-- (`holders`).
--
-- Every array's metatable says what its items are (`of`: "int", "Dog", "any" for a plain
-- Array), so it shows its floats as floats and can be checked when taken out of a plain Array.

local NONE = table.freeze({})
local HOLE = table.freeze({})
V.NONE = NONE

-- A value going into an array: nothing is kept as NONE.
local function keep(x)
	if x == nil then
		return NONE
	end
	return x
end
V.keep = keep

-- Which arrays and grids each module has gone into, and where in each: only noted for modules,
-- and let go of with the module or the array. Each array or grid holding it notes the key it's
-- the item of (a square's place in a grid), AS_KEY when it's a key itself, or MANY when it went
-- in more than once, or under a key that's a module, so destroying it looks through that one
-- array (0.32). A key noted is checked before it's used: the item there may have changed since.
local holders = setmetatable({}, { __mode = "k" })
local MANY = table.freeze({})
local AS_KEY = table.freeze({})

-- For tests only (tests/speed.rs): with `V.old_ways_032()`, destroying a module looks through
-- every array and grid holding it, item by item, as before 0.32.
local scan_on_destroy = false

-- Whether module `v` is still where `note` says in array or grid `t`.
local function held_at(t, note, v): boolean
	local cells = t.cells
	if cells ~= nil then
		return cells[note] == v
	end
	local vs = t.vs
	if note == AS_KEY then
		return vs ~= nil and vs[v] ~= nil
	end
	if vs == nil then
		return type(note) == "number" and t[note + 1] == v
	end
	return vs[note] == v
end

-- A value going into array or grid `t` as the item of key `k` (a square's place in a grid,
-- AS_KEY for a key, or MANY when that isn't known): a module notes that `t` holds it, and where.
local function hold(t, v, k)
	if type(v) == "table" then
		local meta = getmetatable(v)
		if meta ~= nil and rawget(meta, "__module") == true then
			local held = holders[v]
			if held == nil then
				held = setmetatable({}, { __mode = "k" })
				holders[v] = held
			end
			if type(k) == "table" and k ~= AS_KEY then
				k = MANY -- a module or an option as the key: not kept, so nothing is held on to
			end
			local before = held[t]
			if before == nil or before == k then
				held[t] = k
			elseif before ~= MANY then
				-- Still where it went in before: it's in `t` more than once now.
				held[t] = if held_at(t, before, v) then MANY else k
			end
		end
	end
end

-- Every item of a plain list (or the items `vs` of the fuller form, or a grid's squares), going
-- into `t`. `shift` is 1 for a plain list, whose keys are one less than their places.
local function hold_all(t, list, shift: number)
	for i, v in list do
		if type(v) == "table" then
			hold(t, v, if shift == 1 then i - 1 else i)
		end
	end
end

-- A value coming out of an array.
local function out(x)
	if x == NONE then
		return nil
	end
	return x
end

-- Whether an item is there to be used by tools: not nothing, and not a destroyed module.
local function present(x): boolean
	if x == NONE or x == nil then
		return false
	end
	return not (type(x) == "table" and x.__gone == true)
end

local array_metas = {}
local function array_meta(of: string)
	local meta = array_metas[of]
	if meta == nil then
		meta = {
			__cas = "Array",
			of = of,
			word = if of == "any" then "Array" else "Array(" .. of .. ")",
		}
		array_metas[of] = meta
	end
	return meta
end

-- An array written as a list: V.list({10, 20, 30}, "int").
function V.list(items, of: string)
	hold_all(items, items, 1)
	return setmetatable(items, array_meta(of))
end

-- Arrays and grids being looped through. A loop goes through the items as they were when it
-- started, so adding or removing items inside the loop doesn't upset it. Rather than copying
-- the items at the start of every loop, each loop notes that it's going through the array (a
-- walk), and reads the array itself; only when something is about to change an array that
-- has walks is a copy made, as the array still is, and every walk under way goes on through
-- that copy (`changing`). Walks are kept weakly: a loop left early (`stop`, `return`, a
-- problem) is let go of with its loop, and at worst a change copies once for it.
local walks = setmetatable({}, { __mode = "k" })

-- A new walk through array or grid `t`, and the set of walks it's in.
local function walk(t)
	local set = walks[t]
	if set == nil then
		set = setmetatable({}, { __mode = "k" })
		walks[t] = set
	end
	local w = {}
	set[w] = true
	return w, set
end

-- Before anything changes array or grid `t`: each walk going through it gets a copy of it as it
-- is now, to go on through.
local function changing(t)
	local set = walks[t]
	if set == nil or next(set) == nil then
		return
	end
	local copy
	if t.cells ~= nil then
		copy = table.clone(t.cells)
	elseif t.vs == nil then
		copy = table.clone(t)
	else
		copy = { ks = table.clone(t.ks), vs = table.clone(t.vs) }
	end
	for w in set do
		w.copy = copy
	end
	table.clear(set)
end
V.changing = changing

-- The fuller form, made in place from a plain list.
local function to_full(t)
	local n = #t
	local ks, vs, at = table.create(n), {}, {}
	for i = 1, n do
		local k = i - 1
		ks[i] = k
		vs[k] = t[i]
		at[k] = i
	end
	table.clear(t)
	t.ks, t.vs, t.at, t.n, t.top, t.holes = ks, vs, at, n, n, 0
	-- Whether its whole-number keys are in ks smallest first, so the largest is the last one
	-- in it (0.32): true until a key smaller than one already there is added.
	t.ordered = true
end

-- Gives an item its key, adding the key at the end when it's new.
@native local function put(t, k, v)
	local vs = t.vs
	if vs == nil then
		if type(k) == "number" then
			local n = #t
			if k >= 0 and k < n then
				t[k + 1] = v
				return
			elseif k == n then
				t[n + 1] = v
				return
			end
		end
		to_full(t)
		vs = t.vs
	end
	if vs[k] == nil then
		if type(k) == "table" then
			hold(t, k, AS_KEY) -- a module as a key leaves with it when it's destroyed
		end
		local ks = t.ks
		local i = #ks + 1
		ks[i] = k
		t.at[k] = i
		t.n += 1
		if type(k) == "number" then
			if k >= t.top then
				t.top = k + 1
			else
				t.ordered = false
			end
		end
	end
	vs[k] = v
end

-- An array written with keys: V.map({"sword", 10, "apple", 2}, "int"). Keys that are just the
-- positions 0, 1, 2… in order make a plain list.
function V.map(pairs, of: string)
	local t = setmetatable({}, array_meta(of))
	for i = 1, #pairs, 2 do
		put(t, pairs[i], pairs[i + 1])
		hold(t, pairs[i + 1], pairs[i])
	end
	return t
end

-- scores[k]: the item, or nothing when there's no such key.
@native function V.get(t, k)
	local vs = t.vs
	if vs == nil then
		if type(k) == "number" then
			return out(t[k + 1])
		end
		return nil
	end
	return out(vs[k])
end

-- A key as it's written in Cas, for messages: text in quotes, an option by its path.
local function key_written(k): string
	if type(k) == "string" then
		return '"' .. k .. '"'
	elseif type(k) == "table" and k.path then
		return k.state .. "." .. k.path
	elseif type(k) == "table" then
		return V.show_any(k) -- a module
	end
	return V.int_text(k)
end

-- scores[k], where the key must be there (decision 164): the item, which may be nothing, or a
-- problem when there's no such key. `where` is the array as written, `wk` the key as written,
-- and `fallback` a fallback to suggest.
function V.item(t, k, where: string, wk: string, fallback: string)
	local vs = t.vs
	if vs == nil then
		if type(k) == "number" and k >= 0 and k < #t then
			return out(t[k + 1])
		end
	elseif vs[k] ~= nil then
		return out(vs[k])
	end
	stop(
		"`"
			.. where
			.. "` has no key `"
			.. key_written(k)
			.. "`. Use `"
			.. where
			.. ".get("
			.. wk
			.. ")` when it might be missing, or `"
			.. where
			.. ".get("
			.. wk
			.. ", "
			.. fallback
			.. ")` for a fallback."
	)
end

-- prices.get(k, fallback): the fallback when there's no such key, or it holds nothing.
function V.get_or(t, k, fallback)
	local v = V.get(t, k)
	if v == nil or (type(v) == "table" and v.__gone == true) then
		return fallback
	end
	return v
end

-- scores[k]: v;
function V.set(t, k, v)
	changing(t)
	put(t, k, keep(v))
	hold(t, v, k)
end

-- scores.add(v): to the end, with the next whole-number key.
@native function V.add(t, v)
	changing(t)
	if t.vs == nil then
		local n = #t
		t[n + 1] = keep(v)
		hold(t, v, n)
		return
	end
	local k = t.top
	put(t, k, keep(v))
	hold(t, v, k)
end

-- Drops the HOLEs from ks once there are many, so it doesn't keep growing.
local function tidy_holes(t)
	local ks, at = t.ks, t.at
	local kept = table.create(t.n)
	for _, k in ks do
		if k ~= HOLE then
			kept[#kept + 1] = k
			at[k] = #kept
		end
	end
	t.ks, t.holes = kept, 0
end

-- scores.remove(k): the other items keep their keys. A key that isn't there does nothing.
function V.remove(t, k)
	changing(t)
	local vs = t.vs
	if vs == nil then
		if type(k) ~= "number" then
			return
		end
		local n = #t
		if n > 0 and k == n - 1 then
			t[n] = nil -- the last item: still a plain list
			return
		end
		if k < 0 or k >= n then
			return
		end
		to_full(t)
		vs = t.vs
	end
	if vs[k] == nil then
		return
	end
	vs[k] = nil
	local i = t.at[k]
	t.at[k] = nil
	local ks = t.ks
	ks[i] = HOLE
	t.holes += 1
	t.n -= 1
	if i == #ks then
		-- The last in ks: it and the holes before it go, so ks doesn't keep growing (0.32).
		while i > 0 and ks[i] == HOLE do
			ks[i] = nil
			i -= 1
			t.holes -= 1
		end
	end
	if type(k) == "number" and k == t.top - 1 then
		local top = 0
		if t.ordered then
			-- The largest whole-number key left is the last one in ks.
			for j = #ks, 1, -1 do
				local key = ks[j]
				if type(key) == "number" then
					top = key + 1
					break
				end
			end
		else
			for key in vs do
				if type(key) == "number" and key >= top then
					top = key + 1
				end
			end
		end
		t.top = top
	end
	-- Tidied once an eighth are holes (0.32; once half were, before), so `first()` and loops
	-- never step over many.
	if t.holes > 16 and t.holes * 8 > t.n then
		tidy_holes(t)
	end
end

-- scores.remove(value: v): removes the first item, in the order added, that is the same as v
-- (as `==` compares them), and only that one; the others keep their keys. When no item is
-- the same, nothing happens.
function V.remove_value(t, v)
	local vs = t.vs
	if vs == nil then
		for i = 1, #t do
			if V.equal(out(t[i]), v) then
				V.remove(t, i - 1)
				return
			end
		end
		return
	end
	for _, k in t.ks do
		if k ~= HOLE and V.equal(out(vs[k]), v) then
			V.remove(t, k)
			return
		end
	end
end

-- scores.clear(): no items, and a plain list again.
function V.clear(t)
	changing(t)
	table.clear(t)
end

function V.size(t): number
	return t.n or #t
end

function V.has(t, k): boolean
	local vs = t.vs
	if vs == nil then
		return type(k) == "number" and k >= 0 and k < #t and k % 1 == 0
	end
	return vs[k] ~= nil
end

-- The items in order, as they're kept (NONE for nothing), in a new plain table.
local function items(t)
	local vs = t.vs
	if vs == nil then
		return table.clone(t)
	end
	local list = table.create(t.n)
	for _, k in t.ks do
		if k ~= HOLE then
			list[#list + 1] = vs[k]
		end
	end
	return list
end

-- The keys and items of the fuller form in order, in two new plain tables.
local function keys_and_items(t)
	local vs = t.vs
	local ks, list = table.create(t.n), table.create(t.n)
	for _, k in t.ks do
		if k ~= HOLE then
			ks[#ks + 1] = k
			list[#list + 1] = vs[k]
		end
	end
	return ks, list
end

-- For tests only (tests/speed.rs): with `V.copy_every_loop` set, every loop copies its array
-- as it starts, as before 0.30, so the two ways can be compared.
local function copied_each(t)
	local ks, list
	if t.vs == nil then
		list = table.clone(t)
	else
		ks, list = keys_and_items(t)
	end
	local i = 0
	return function()
		i += 1
		local v = list[i]
		if v == nil then
			return nil
		end
		return if ks then ks[i] else i - 1, out(v)
	end
end

-- For `loop (key k, int s in scores)`: each key and item, in order, as they were when the loop
-- started, so adding or removing items inside the loop doesn't upset it. A stable helper for
-- hosts too (docs/host-api.md), going through an array given to a host's call: so it refuses
-- plainly anything that isn't an array.
function V.each(t)
	local meta = type(t) == "table" and getmetatable(t)
	if not meta or rawget(meta, "__cas") ~= "Array" then
		local what = if t == nil then "nothing" elseif type(t) == "table" and meta and type(rawget(meta, "__cas")) == "string" then "a `" .. rawget(meta, "__cas") .. "`" else "a " .. type(t)
		V.stop("`V.each` goes through an array's keys and items, and was given " .. what .. ". Give it an array, like `for key, item in V.each(list) do … end`; ask whether a value is nothing first.")
	end
	if V.copy_every_loop then
		return copied_each(t)
	end
	local w, set = walk(t)
	local i = 0
	if t.vs == nil then
		-- A plain list: its keys are the positions.
		return function()
			i += 1
			local v = (w.copy or t)[i]
			if v == nil then
				set[w] = nil
				return nil
			end
			return i - 1, out(v)
		end
	end
	return function()
		local from = w.copy or t
		local ks = from.ks
		while true do
			i += 1
			local k = ks[i]
			if k == nil then
				set[w] = nil
				return nil
			end
			if k ~= HOLE then
				return k, out(from.vs[k])
			end
		end
	end
end

-- A loop through an array or grid, written in the program's own code (0.32): rather than
-- calling a function for each item, the loop reads the items itself, as `V.each` would:
--
--   local w = V.walk(t); local i = 0
--   while true do
--       i += 1
--       local k, v
--       if w.full then k, v, i = V.walk_full(w, t, i) else v = (w.copy or t)[i]; k = i - 1 end
--       if v == nil then V.walk_end(w); break end
--       …
--
-- `w.copy` is the array as it was when the loop started, once something has changed it; the
-- fuller form's keys are found by `V.walk_full`, which steps over the holes.
@native function V.walk(t)
	local w, set = walk(t)
	w.set = set
	w.full = t.vs ~= nil
	return w
end

-- The next key and item of the fuller form from place `i` on, and the place they're at: no key
-- and no item at the end.
@native function V.walk_full(w, t, i: number)
	local from = w.copy or t
	local ks = from.ks
	while true do
		local k = ks[i]
		if k == nil then
			return nil, nil, i
		end
		if k ~= HOLE then
			return k, from.vs[k], i
		end
		i += 1
	end
end

-- The loop has ended: the array needn't be copied for it any more.
function V.walk_end(w)
	w.set[w] = nil
end

-- A new plain list of the items the tools look at, with the same item type.
local function new_list(t, list)
	hold_all(list, list, 1)
	return setmetatable(list, getmetatable(t))
end

local function present_items(t)
	local list = items(t)
	local kept = table.create(#list)
	for _, v in list do
		if present(v) then
			kept[#kept + 1] = v
		end
	end
	return kept
end

-- Tools that take a rule skip items that are nothing, and destroyed modules, so a rule is
-- never handed something that isn't there, and no tool hands back a module that's gone. They
-- go through the array as it was when they started, as a loop does: without copying it, unless
-- the rule changes it (0.32).
@native function V.find(t, rule)
	local found = {}
	local w = V.walk(t)
	local full, i = w.full, 0
	while true do
		i += 1
		local k, v
		if full then
			k, v, i = V.walk_full(w, t, i)
		else
			v = (w.copy or t)[i]
		end
		if v == nil then
			break
		end
		if present(v) and rule(v) then
			found[#found + 1] = v
		end
	end
	V.walk_end(w)
	return new_list(t, found)
end

@native function V.first_where(t, rule)
	local w = V.walk(t)
	local full, i = w.full, 0
	while true do
		i += 1
		local k, v
		if full then
			k, v, i = V.walk_full(w, t, i)
		else
			v = (w.copy or t)[i]
		end
		if v == nil then
			break
		end
		if present(v) and rule(v) then
			V.walk_end(w)
			return v
		end
	end
	V.walk_end(w)
	return nil
end

function V.any(t, rule): boolean
	return V.first_where(t, rule) ~= nil
end

@native function V.all(t, rule): boolean
	local w = V.walk(t)
	local full, i = w.full, 0
	while true do
		i += 1
		local k, v
		if full then
			k, v, i = V.walk_full(w, t, i)
		else
			v = (w.copy or t)[i]
		end
		if v == nil then
			break
		end
		if present(v) and not rule(v) then
			V.walk_end(w)
			return false
		end
	end
	V.walk_end(w)
	return true
end

@native function V.count_where(t, rule): number
	local n = 0
	local w = V.walk(t)
	local full, i = w.full, 0
	while true do
		i += 1
		local k, v
		if full then
			k, v, i = V.walk_full(w, t, i)
		else
			v = (w.copy or t)[i]
		end
		if v == nil then
			break
		end
		if present(v) and rule(v) then
			n += 1
		end
	end
	V.walk_end(w)
	return n
end

-- first() and last(): the item as it is (nothing, or a destroyed module, counts as nothing).
function V.first(t)
	local vs = t.vs
	if vs == nil then
		return out(t[1])
	end
	for _, k in t.ks do
		if k ~= HOLE then
			return out(vs[k])
		end
	end
	return nil
end

function V.last(t)
	local vs = t.vs
	if vs == nil then
		return out(t[#t])
	end
	local ks = t.ks
	for i = #ks, 1, -1 do
		local k = ks[i]
		if k ~= HOLE then
			return out(vs[k])
		end
	end
	return nil
end

@native local function less(a, b): boolean
	if type(a) == "table" then
		return V.big_compare(a, b) < 0
	elseif type(a) == "string" then
		return V.text_compare(a, b) < 0
	end
	return a < b
end

-- A stable sort: items the rule doesn't put in front keep their order. `before(a, b)` says
-- whether a goes before b.
@native local function merge_sort(list, before)
	local n = #list
	if n < 2 then
		return list
	end
	local from, to = list, table.create(n)
	local width = 1
	while width < n do
		local i = 1
		while i <= n do
			local mid = math.min(i + width, n + 1)
			local stop_at = math.min(i + 2 * width, n + 1)
			local a, b, k = i, mid, i
			while a < mid and b < stop_at do
				if before(from[b], from[a]) then
					to[k] = from[b]
					b += 1
				else
					to[k] = from[a]
					a += 1
				end
				k += 1
			end
			while a < mid do
				to[k] = from[a]
				a += 1
				k += 1
			end
			while b < stop_at do
				to[k] = from[b]
				b += 1
				k += 1
			end
			i += 2 * width
		end
		from, to = to, from
		width *= 2
	end
	return from
end

function V.sort(t)
	local list = present_items(t)
	if type(list[1]) == "string" then
		return new_list(t, V.text_sort(list, merge_sort))
	end
	return new_list(t, merge_sort(list, less))
end

function V.sort_by(t, rule)
	return new_list(t, merge_sort(present_items(t), rule))
end

-- scores.shuffle(), or scores.shuffle(dice) with a game's own generator `g`.
function V.shuffle(t, g)
	local list = present_items(t)
	for i = #list, 2, -1 do
		local j = random.whole(1, i, g)
		list[i], list[j] = list[j], list[i]
	end
	return new_list(t, list)
end

-- The items that are there, straight from the array, for the tools below: they run none of the
-- program's code, so nothing can change the array while they look (0.32: no copy is made).
-- Gives the list to go through and whether it's the fuller form's keys, to look each up in `vs`.
local function now(t)
	local vs = t.vs
	if vs == nil then
		return t, nil
	end
	return t.ks, vs
end

-- scores.sum(): `kind` is "int", "float" or "bigInt".
@native function V.sum(t, kind: string)
	local list, vs = now(t)
	if kind == "bigInt" then
		local total = V.big(0)
		for _, v in list do
			if vs then
				if v == HOLE then
					continue
				end
				v = vs[v]
			end
			if present(v) then
				total = V.big_add(total, v)
			end
		end
		return total
	end
	local total = 0
	for _, v in list do
		if vs then
			if v == HOLE then
				continue
			end
			v = vs[v]
		end
		if present(v) then
			total += v
		end
	end
	if kind == "int" then
		return V.whole(total)
	end
	return total
end

@native function V.min(t)
	local best = nil
	local list, vs = now(t)
	for _, v in list do
		if vs then
			if v == HOLE then
				continue
			end
			v = vs[v]
		end
		if present(v) and (best == nil or less(v, best)) then
			best = v
		end
	end
	return best
end

@native function V.max(t)
	local best = nil
	local list, vs = now(t)
	for _, v in list do
		if vs then
			if v == HOLE then
				continue
			end
			v = vs[v]
		end
		if present(v) and (best == nil or less(best, v)) then
			best = v
		end
	end
	return best
end

-- scores.contains(v): whether any item is the same as v. contains(nothing) asks whether any
-- item is nothing.
function V.contains_value(t, v): boolean
	for _, item in items(t) do
		if V.equal(out(item), v) then
			return true
		end
	end
	return false
end

-- has(value: v) and remove(value: v) for an array of ints, floats, text, bools, options or
-- modules (0.32): for these, `==` is whether two are the very same value, so each item is
-- compared as it is, with nothing copied. Nothing, or a module that's gone, is asked about the
-- general way, which counts it as the same as an item that's nothing.
@native function V.has_plain(t, v): boolean
	if v == nil or (type(v) == "table" and v.__gone == true) then
		return V.contains_value(t, v)
	end
	local list, vs = now(t)
	for _, item in list do
		if vs then
			if item == HOLE then
				continue
			end
			item = vs[item]
		end
		if rawequal(item, v) then
			return true
		end
	end
	return false
end

function V.remove_plain(t, v)
	if v == nil or (type(v) == "table" and v.__gone == true) then
		V.remove_value(t, v)
		return
	end
	local vs = t.vs
	if vs == nil then
		for i = 1, #t do
			if rawequal(t[i], v) then
				V.remove(t, i - 1)
				return
			end
		end
		return
	end
	for _, k in t.ks do
		if k ~= HOLE and rawequal(vs[k], v) then
			V.remove(t, k)
			return
		end
	end
end

-- Random.pick(loot): one item that's there, or nothing when there's none. `g` is a game's own
-- generator (`dice.pick(loot)`), or nil for the shared one. The items there are counted, then
-- the one picked is found (0.32: no list of them is made).
@native function V.pick(t, g)
	local list, vs = now(t)
	local count = 0
	for _, v in list do
		if vs then
			if v == HOLE then
				continue
			end
			v = vs[v]
		end
		if present(v) then
			count += 1
		end
	end
	if count == 0 then
		return nil
	end
	local picked = random.whole(1, count, g)
	for _, v in list do
		if vs then
			if v == HOLE then
				continue
			end
			v = vs[v]
		end
		if present(v) then
			picked -= 1
			if picked == 0 then
				return v
			end
		end
	end
	return nil
end

-- The tools below as they were before 0.32, each copying the array first: for tests only
-- (tests/speed.rs), through `V.old_ways_032()`, with destroying looking through every array.
local old = {}
table.insert(OLD_WAYS, function()
	for name, f in old do
		V[name] = f
	end
	scan_on_destroy = true
end)

-- Tools that take a rule skip items that are nothing, and destroyed modules, so a rule is
-- never handed something that isn't there, and no tool hands back a module that's gone.
function old.find(t, rule)
	local found = {}
	for _, v in items(t) do
		if present(v) and rule(v) then
			found[#found + 1] = v
		end
	end
	return new_list(t, found)
end

function old.first_where(t, rule)
	for _, v in items(t) do
		if present(v) and rule(v) then
			return v
		end
	end
	return nil
end

function old.any(t, rule): boolean
	return old.first_where(t, rule) ~= nil
end

function old.all(t, rule): boolean
	for _, v in items(t) do
		if present(v) and not rule(v) then
			return false
		end
	end
	return true
end

function old.count_where(t, rule): number
	local n = 0
	for _, v in items(t) do
		if present(v) and rule(v) then
			n += 1
		end
	end
	return n
end

-- scores.sum(): `kind` is "int", "float" or "bigInt".
function old.sum(t, kind: string)
	local list = present_items(t)
	if kind == "bigInt" then
		local total = V.big(0)
		for _, v in list do
			total = V.big_add(total, v)
		end
		return total
	end
	local total = 0
	for _, v in list do
		total += v
	end
	if kind == "int" then
		return V.whole(total)
	end
	return total
end

function old.min(t)
	local best = nil
	for _, v in present_items(t) do
		if best == nil or less(v, best) then
			best = v
		end
	end
	return best
end

function old.max(t)
	local best = nil
	for _, v in present_items(t) do
		if best == nil or less(best, v) then
			best = v
		end
	end
	return best
end

-- scores.contains(v): whether any item is the same as v. contains(nothing) asks whether any
-- item is nothing.
function old.contains_value(t, v): boolean
	for _, item in items(t) do
		if V.equal(out(item), v) then
			return true
		end
	end
	return false
end

-- Random.pick(loot): one item that's there, or nothing when there's none. `g` is a game's own
-- generator (`dice.pick(loot)`), or nil for the shared one.
function old.pick(t, g)
	local list = present_items(t)
	if #list == 0 then
		return nil
	end
	return list[random.whole(1, #list, g)]
end

-- Random.weighted(loot): one of the array's keys, each as likely as its number says: with
-- ["sword": 1, "apple": 5], an apple five times as often as a sword. Items that are nothing,
-- and numbers of 0, are never picked; when nothing can be, it gives nothing.
function V.weighted(t, g)
	local keys, upto, total = {}, {}, 0
	local function take(k, w)
		if w == nil or w == NONE then
			return
		end
		if w < 0 then
			stop(
				"Random.weighted picks each key as likely as its number says, and the number at key "
					.. V.show_any(k, false, true)
					.. " is "
					.. V.show_any(w)
					.. ", below 0, which can't say how likely. Give each a number of 0 or more (0 is never picked), like `Random.weighted([\"sword\": 1, \"apple\": 5])`."
			)
		end
		if w > 0 then
			total += w
			keys[#keys + 1] = k
			upto[#upto + 1] = total
		end
	end
	local vs = t.vs
	if vs == nil then
		for i = 1, #t do
			take(i - 1, t[i])
		end
	else
		for _, k in t.ks do
			if k ~= HOLE then
				take(k, vs[k])
			end
		end
	end
	if #keys == 0 then
		return nil
	end
	local r = random.float_of(g) * total
	for i, u in upto do
		if r < u then
			return keys[i]
		end
	end
	return keys[#keys]
end

-- line.split(","): the pieces between the commas. An empty separator gives each letter.
function V.split(s: string, sep: string)
	local pieces = {}
	if sep == "" then
		for _, code in utf8.codes(s) do
			pieces[#pieces + 1] = utf8.char(code)
		end
		return V.list(pieces, "string")
	end
	local start = 1
	while true do
		local i, j = string.find(s, sep, start, true)
		if i == nil then
			pieces[#pieces + 1] = string.sub(s, start)
			break
		end
		pieces[#pieces + 1] = string.sub(s, start, i - 1)
		start = j + 1
	end
	return V.list(pieces, "string")
end

-- A rule handed items from a plain Array, each checked to be the type it takes.
function V.taking(rule, first, second)
	if second == nil then
		return function(a)
			return rule(first(a))
		end
	end
	return function(a, b)
		return rule(first(a), second(b))
	end
end

-- For tests: whether an array is still a plain, fast list.
function V.is_plain_list(t): boolean
	return t.vs == nil
end

---------------------------------------------------------------------------------------------
-- Grids: squares in rows and columns, kept in one list row by row, square (x, y) at
-- [y * width + x + 1].

local grid_metas = {}
local function grid_meta(of: string)
	local meta = grid_metas[of]
	if meta == nil then
		meta = { __cas = "Grid", of = of, word = "Grid(" .. of .. ")" }
		grid_metas[of] = meta
	end
	return meta
end

-- Grid.filled(width, height, start)
function V.grid(width: number, height: number, start, of: string)
	if width < 0 or height < 0 then
		stop(
			"A grid can't be "
				.. V.int_text(width)
				.. " wide and "
				.. V.int_text(height)
				.. " high: its width and height are 0 or more. Give it a size like `Grid.filled(20, 10, 0)`."
		)
	end
	local cells = table.create(width * height, keep(start))
	local g = setmetatable({ w = width, h = height, cells = cells }, grid_meta(of))
	hold(g, start, MANY)
	return g
end

function V.grid_get(g, x: number, y: number)
	if x < 0 or y < 0 or x >= g.w or y >= g.h then
		return nil
	end
	return out(g.cells[y * g.w + x + 1])
end

-- tiles.get(x, y, fallback): the fallback when the place is outside the grid, or the square
-- holds nothing.
function V.grid_get_or(g, x: number, y: number, fallback)
	local v = V.grid_get(g, x, y)
	if v == nil or (type(v) == "table" and v.__gone == true) then
		return fallback
	end
	return v
end

-- tiles[x, y], where the square must be in the grid (decision 164): the square, or a problem
-- when the place is outside it.
function V.grid_item(g, x: number, y: number, where: string, wk: string, fallback: string)
	if x < 0 or y < 0 or x >= g.w or y >= g.h then
		stop(
			"`"
				.. where
				.. "` has no square at "
				.. V.int_text(x)
				.. ", "
				.. V.int_text(y)
				.. ": it's "
				.. V.int_text(g.w)
				.. " wide and "
				.. V.int_text(g.h)
				.. " high, counted from 0. Use `"
				.. where
				.. ".get("
				.. wk
				.. ")` when it might be outside, or `"
				.. where
				.. ".get("
				.. wk
				.. ", "
				.. fallback
				.. ")` for a fallback."
		)
	end
	return out(g.cells[y * g.w + x + 1])
end

function V.grid_set(g, x: number, y: number, v, where: string)
	if x < 0 or y < 0 or x >= g.w or y >= g.h then
		stop(
			where
				.. "["
				.. V.int_text(x)
				.. ", "
				.. V.int_text(y)
				.. "] is outside the grid, which is "
				.. V.int_text(g.w)
				.. " wide and "
				.. V.int_text(g.h)
				.. " high, so it can't be given a value. Ask first: `is x < "
				.. where
				.. ".width() && y < "
				.. where
				.. ".height()? then { … }`."
		)
	end
	changing(g)
	local i = y * g.w + x + 1
	g.cells[i] = keep(v)
	hold(g, v, i)
end

-- For `loop (int x, int y, int tile in tiles)`: row by row, the top row first.
function V.grid_each(g)
	local w = g.w
	if V.copy_every_loop then
		local cells = table.clone(g.cells)
		local i = 0
		return function()
			i += 1
			local v = cells[i]
			if v == nil then
				return nil
			end
			local x = (i - 1) % w
			return x, (i - 1 - x) // w, out(v)
		end
	end
	local walking, set = walk(g)
	local i = 0
	return function()
		i += 1
		local v = (walking.copy or g.cells)[i]
		if v == nil then
			set[walking] = nil
			return nil
		end
		local x = (i - 1) % w
		return x, (i - 1 - x) // w, out(v)
	end
end

-- `destroy`: the module leaves every array holding it, as `remove` would, and every grid square
-- holding it holds nothing. Where it went in once, its key is noted, so only that key is
-- looked at; where it went in more than once, the array is looked through.
function V.let_go(thing)
	local held = holders[thing]
	if held == nil then
		return
	end
	holders[thing] = nil
	for t, note in held do
		if scan_on_destroy then
			note = MANY
		end
		local grid = rawget(getmetatable(t), "__cas") == "Grid"
		if note ~= MANY and not held_at(t, note, thing) then
			-- It was taken out, or something else put in its place, since: nothing to do. A grid
			-- still gets ready for a change, as when it was looked through.
			if grid then
				changing(t)
			end
		elseif grid then
			changing(t)
			local cells = t.cells
			if note ~= MANY then
				cells[note] = NONE
			else
				for i, v in cells do
					if v == thing then
						cells[i] = NONE
					end
				end
			end
		elseif note ~= MANY then
			V.remove(t, if note == AS_KEY then thing else note)
		else
			-- Its keys first, then each removed, so removing doesn't upset the looking. The
			-- module itself may be a key too.
			local keys = {}
			if t.vs ~= nil and t.vs[thing] ~= nil then
				keys[1] = thing
			end
			if t.vs == nil then
				for i, v in t do
					if v == thing then
						keys[#keys + 1] = i - 1
					end
				end
			else
				for _, k in t.ks do
					if k ~= HOLE and k ~= thing and t.vs[k] == thing then
						keys[#keys + 1] = k
					end
				end
			end
			-- From the last, so a plain list stays plain when it can.
			for i = #keys, 1, -1 do
				V.remove(t, keys[i])
			end
		end
	end
end

---------------------------------------------------------------------------------------------
-- Arrays and grids inside data blocks. A data block is copied when handed over, and the
-- arrays and grids it holds are copied along with it. A data block is never changed once
-- made, so it can share its arrays with its copies, as long as no array inside one is ever
-- changed in place: an array is copied as it goes in, as it's taken out to be kept, and
-- before it's changed (V.changed).

local function is_held(x): boolean
	if type(x) ~= "table" then
		return false
	end
	local meta = getmetatable(x)
	return meta ~= nil and (rawget(meta, "__cas") == "Array" or rawget(meta, "__cas") == "Grid")
end

-- A copy of an array or grid, and of the arrays and grids inside it. Anything else is given
-- back as it is.
function V.copy_held(x)
	if not is_held(x) then
		return x
	end
	local copy = setmetatable(table.clone(x), getmetatable(x))
	if rawget(getmetatable(x), "__cas") == "Grid" then
		local cells = table.clone(x.cells)
		for i, v in cells do
			cells[i] = V.copy_held(v)
		end
		copy.cells = cells
		hold_all(copy, cells, 0)
	elseif x.vs ~= nil then
		copy.ks, copy.at = table.clone(x.ks), table.clone(x.at)
		local vs = table.clone(x.vs)
		for k, v in vs do
			vs[k] = V.copy_held(v)
			if type(k) == "table" then
				hold(copy, k, AS_KEY)
			end
		end
		copy.vs = vs
		hold_all(copy, vs, 0)
	else
		for i, v in copy do
			copy[i] = V.copy_held(v)
		end
		hold_all(copy, copy, 1)
	end
	return copy
end

-- An array or grid kept in a data block, changed: a copy, changed with `f(copy, …)`, so the
-- data block and its copies keep the one they had.
function V.changed(old, f, ...)
	local copy = V.copy_held(old)
	f(copy, ...)
	return copy
end

-- Whether two arrays (or grids) held in data blocks hold the same: the same keys, in the same
-- order, with items that are the same.
local function same_value(x, y): boolean
	if is_held(x) and is_held(y) then
		return V.same_held(x, y)
	end
	return V.equal(x, y)
end

function V.same_held(a, b): boolean
	if getmetatable(a) ~= getmetatable(b) then
		return false
	end
	if rawget(getmetatable(a), "__cas") == "Grid" then
		if a.w ~= b.w or a.h ~= b.h then
			return false
		end
		for i, v in a.cells do
			if not same_value(out(v), out(b.cells[i])) then
				return false
			end
		end
		return true
	end
	local function both(t)
		if t.vs == nil then
			local ks = table.create(#t)
			for i = 1, #t do
				ks[i] = i - 1
			end
			return ks, t
		end
		return keys_and_items(t)
	end
	local ka, ia = both(a)
	local kb, ib = both(b)
	if #ka ~= #kb then
		return false
	end
	for i, k in ka do
		if not V.equal(k, kb[i]) or not same_value(out(ia[i]), out(ib[i])) then
			return false
		end
	end
	return true
end
V.is_held = is_held

---------------------------------------------------------------------------------------------
-- More list tools (0.38). Like `find`, each gives a new list, positions from 0, and never
-- changes the one it's used on. Those with a rule go through the array as a loop does (0.32):
-- without copying it unless the rule changes it, and skipping items that are nothing.

-- `units.convert(Unit u => u.at)`: each item turned into what the rule gives, in order. `of` is
-- what the new list holds, as the translator knows it. What the rule gives may be nothing.
@native function V.convert(t, rule, of: string)
	local made = table.create(t.n or #t)
	local n = 0
	local w = V.walk(t)
	local full, i = w.full, 0
	while true do
		i += 1
		local k, v
		if full then
			k, v, i = V.walk_full(w, t, i)
		else
			v = (w.copy or t)[i]
		end
		if v == nil then
			break
		end
		if present(v) then
			n += 1
			local x = rule(v)
			if x == nil then
				x = NONE
			end
			made[n] = x
		end
	end
	V.walk_end(w)
	return V.list(made, of)
end

-- `units.sum(Unit u => u.cost)`: what the rule gives for each item, added up. `kind` is "int"
-- or "float", as the rule gives.
function V.sum_by(t, rule, kind: string): number
	local total = 0
	local w = V.walk(t)
	local full, i = w.full, 0
	while true do
		i += 1
		local k, v
		if full then
			k, v, i = V.walk_full(w, t, i)
		else
			v = (w.copy or t)[i]
		end
		if v == nil then
			break
		end
		if present(v) then
			local n = rule(v)
			if n == nil then
				stop("The rule in .sum() gave nothing for an item, so it can't be added up. Give back a number for every item, like `u.cost ?? 0`.")
			end
			total += n
		end
	end
	V.walk_end(w)
	if kind == "int" then
		return V.whole(total)
	end
	return total
end

-- `units.min(Unit u => u.at.distanceSquaredTo(here))`: the item the rule gives the smallest
-- number for (`largest` for max), the first of them when several tie, or nothing when there's
-- none.
@native function V.best_by(t, rule, largest: boolean)
	local best, best_n = nil, 0
	local w = V.walk(t)
	local full, i = w.full, 0
	while true do
		i += 1
		local k, v
		if full then
			k, v, i = V.walk_full(w, t, i)
		else
			v = (w.copy or t)[i]
		end
		if v == nil then
			break
		end
		if present(v) then
			local n = rule(v)
			if n == nil then
				stop("The rule in ." .. (if largest then "max" else "min") .. "() gave nothing for an item, so it can't be compared. Give back a number for every item, like `u.cost ?? 0`.")
			end
			if best == nil or (if largest then n > best_n else n < best_n) then
				best, best_n = v, n
			end
		end
	end
	V.walk_end(w)
	return best
end

-- `list.reverse()`: every item, back to front. Items that are nothing stay, as nothing: this
-- moves items, and never looks at them. `slice` keeps them too.
function V.reverse(t)
	local list = items(t)
	local n = #list
	for i = 1, n // 2 do
		list[i], list[n + 1 - i] = list[n + 1 - i], list[i]
	end
	return new_list(t, list)
end

-- `list.slice(start, last)`: the items from position `start` to position `last`, both included
-- (counted from 0, in the order added); up to the end when `last` runs past it, and none when
-- `last` comes before `start`. Items that are nothing stay.
function V.list_slice(t, start: number, last: number, name: string)
	if start < 0 or last < 0 then
		local which = if start < 0 then "start" else "stop"
		local n = if start < 0 then start else last
		stop(
			name
				.. ".slice("
				.. V.int_text(start)
				.. ", "
				.. V.int_text(last)
				.. ") has a "
				.. which
				.. " below 0 ("
				.. V.int_text(n)
				.. "). Positions are counted from 0, and the stop is included: `"
				.. name
				.. ".slice(0, 2)` is the first three."
		)
	end
	local list
	if t.vs == nil then
		list = table.create(math.max(0, math.min(last + 1, #t) - start))
		table.move(t, start + 1, math.min(last + 1, #t), 1, list)
	else
		local all = items(t)
		list = table.create(math.max(0, math.min(last + 1, #all) - start))
		table.move(all, start + 1, math.min(last + 1, #all), 1, list)
	end
	return new_list(t, list)
end

-- `list.keyOf(value)`: the key of the first item, in the order added, that is `value`, as `==`
-- compares; nothing when none is.
function V.key_of(t, v)
	local vs = t.vs
	if vs == nil then
		for i, item in t do
			if V.equal(out(item), v) then
				return i - 1
			end
		end
		return nil
	end
	for _, k in t.ks do
		if k ~= HOLE and V.equal(out(vs[k]), v) then
			return k
		end
	end
	return nil
end

-- The same for an array of ints, floats, text, bools, options or modules, compared as they are,
-- like `has_plain`.
function V.key_of_plain(t, v)
	if v == nil or (type(v) == "table" and v.__gone == true) then
		return V.key_of(t, v)
	end
	local vs = t.vs
	if vs == nil then
		local i = table.find(t, v)
		return if i == nil then nil else i - 1
	end
	for _, k in t.ks do
		if k ~= HOLE and rawequal(vs[k], v) then
			return k
		end
	end
	return nil
end

-- `words.join(", ")`: every item as text, in the order added, with `between` between each two.
-- Text is put in as it is, nothing as no text (as joining text does), and anything else as
-- `print` shows it; `floats` says the items are floats, which show their point.
function V.join_list(t, between: string, floats: boolean): string
	local list, vs = now(t)
	local parts = table.create(t.n or #t)
	local n = 0
	for _, v in list do
		if vs then
			if v == HOLE then
				continue
			end
			v = vs[v]
		end
		n += 1
		if type(v) == "string" then
			parts[n] = v
		elseif v == NONE or V.gone(v) then
			parts[n] = ""
		else
			parts[n] = V.show_any(v, floats)
		end
	end
	return table.concat(parts, between)
end
