-- Cas's runtime: the helpers every translated program uses.
--
-- Loaded once, before the program. It's given `write`, which shows a piece of text (cas run
-- sends it to the screen; an engine can send it anywhere), the store `Save` keeps saves in,
-- and `problem`, which is told of each problem shown while the game carries on (a program
-- without `strict;`). An engine may also give `chance`, its own random numbers (a table with
-- `float()`, a number from 0 up to 1, and `seed(n)`), so a game plays the same every run; without
-- it, Luau's are used, started from the clock. It gives back the table of helpers that the
-- program receives as `V`.

local write, store, problem, chance = ...
local V = {}

-- Random numbers: the engine's when it gives them, Luau's otherwise.
local random = {}
if chance then
	random.float, random.seed = chance.float, chance.seed
else
	random.float, random.seed = math.random, math.randomseed
	math.randomseed(os.time() + math.floor(os.clock() * 1000000))
end

-- A game's own random numbers (`Random dice: 42;`): a little generator of its own, the same on
-- every computer and apart from the shared ones, kept as one whole number so a save can hold
-- it. It's Park and Miller's (48271 times the last, counted round 2147483647): small, and
-- exact in Luau's numbers.
local RANDOM_ROUND = 2147483647
local own_random_meta = { __name = "Random", __cas = "Random", word = "Random" }

-- Two whole numbers below 2^32 multiplied, counted round 2^32, in halves so every step stays
-- exact in Luau's numbers.
local function times32(a: number, b: number): number
	local high, low = a // 65536, a % 65536
	return ((high * b) % 65536 * 65536 + low * b) % 4294967296
end

-- Stirs a whole number below 2^32 so that seeds close together (1, 2, 3 …) start far apart:
-- the last step of MurmurHash3.
local function stir(h: number): number
	h = bit32.bxor(h, bit32.rshift(h, 16))
	h = times32(h, 0x85ebca6b)
	h = bit32.bxor(h, bit32.rshift(h, 13))
	h = times32(h, 0xc2b2ae35)
	return bit32.bxor(h, bit32.rshift(h, 16))
end

-- A generator started from a seed: any whole number, the same seed giving the same numbers.
function random.own(seed: number)
	local low = seed % 4294967296
	local high = (seed // 4294967296) % 4294967296
	if low ~= low or high ~= high then
		low, high = 0, 0
	end
	-- The golden ratio's bits added first, so 0 isn't left as 0.
	local h = stir(bit32.bxor(stir((math.floor(low) + 0x9e3779b9) % 4294967296), math.floor(high)))
	return setmetatable({ state = h % (RANDOM_ROUND - 1) + 1 }, own_random_meta)
end

-- A generator whose numbers go on from a state a save kept.
function random.own_at(state: number)
	return setmetatable({ state = state }, own_random_meta)
end

function random.is_own(g): boolean
	return type(g) == "table" and getmetatable(g) == own_random_meta
end

-- A number from 0 up to 1: from the game's own generator `g`, or the shared ones when `g` is
-- nil.
@native function random.float_of(g): number
	if g == nil then
		return random.float()
	end
	g.state = (g.state * 48271) % RANDOM_ROUND
	return (g.state - 1) / (RANDOM_ROUND - 1)
end

-- A whole number from `low` to `high`, both included.
@native function random.whole(low: number, high: number, g): number
	return low + math.floor(random.float_of(g) * (high - low + 1))
end

-- For tests only (tests/speed.rs): `V.old_ways_032()` makes the runtime do what 0.32 made
-- faster the way it did before, so the two can be compared. Each part of the runtime adds what
-- it changes.
local OLD_WAYS = {}
function V.old_ways_032()
	for _, f in OLD_WAYS do
		f()
	end
end

-- Whether the program starts with `strict;` (and every program `cas test` runs): any problem
-- stops the whole program. Without it, a problem stops only the piece of code it happened in.
V.strict = false

-- The biggest whole number an int holds: as far as Luau holds whole numbers exactly.
local MOST = 9007199254740991

-- Stops the program with a plain message, naming the Cas line it stopped on: the line of the
-- nearest piece of the program on the way here.
local function stop(message: string): never
	-- Only the debugger sets this: it pauses the program here, before the problem is reported.
	if V.on_problem then
		V.on_problem(message)
	end
	local level = 2
	while true do
		local source, line = debug.info(level, "sl")
		if source == nil then
			break
		end
		local chunk = V.chunk(source)
		if chunk then
			error(chunk .. ":" .. line .. ": " .. message, 0)
		end
		level += 1
	end
	error(message, 0)
end
-- A stable helper for hosts (docs/host-api.md): a host's own call stops the code that called
-- it, with a plain message and the caller's Cas file and line, as Cas's own problems do.
function V.stop(message: string): never
	if type(message) ~= "string" then
		stop("`V.stop` takes the message to show, as text, like `V.stop(\"entity.tileAt( … ) was given nothing.\")`, and was given " .. (if message == nil then "nothing" else "a " .. type(message)) .. ".")
	end
	stop(message)
end

-- The name of a piece of the program from where Luau says code is (`program`, or `program2`
-- for the third file of a program made of several), or nothing for the runtime's own code.
function V.chunk(source: string?): string?
	if source == nil then
		return nil
	end
	local name = if string.sub(source, 1, 1) == "=" then string.sub(source, 2) else source
	if string.match(name, "^program%d*$") then
		return name
	end
	return nil
end

---------------------------------------------------------------------------------------------
-- nothing, and whole numbers

-- A value that mustn't be nothing here.
function V.n(x, message: string)
	if x == nil then
		stop(message)
	end
	return x
end

-- A value found to be nothing where it mustn't be. The program asks first, in its own code,
-- so a value that's there costs no call: `(lives or V.miss("lives is nothing, …"))`.
function V.miss(message: string): never
	stop(message)
end

-- An int, checked to still fit in an int after maths.
@native function V.whole(x: number): number
	if x ~= x or x > MOST or x < -MOST then
		V.too_big()
	end
	return x
end

-- An int that went past the most an int holds. The program asks first, in its own code, when
-- a sum is set straight into a variable or field: `if not (_w >= -M and _w <= M) then
-- V.too_big() end`.
function V.too_big(): never
	stop(
		"A whole number went past 9,007,199,254,740,991, the most an int holds. "
			.. "For bigger numbers, use a bigInt."
	)
end

function V.divide(a: number, b: number, message: string): number
	if b == 0 then
		stop(message)
	end
	return a / b
end

-- The remainder after dividing. It takes the sign of the number divided by: -1 % 5 is 4.
function V.remainder(a: number, b: number, message: string): number
	if b == 0 then
		stop(message)
	end
	return a % b
end

function V.fallback(a, b)
	if a == nil then
		return b
	end
	return a
end

-- The same, working out the fallback only when it's needed (it may call a method).
function V.fallback_later(a, later)
	if a == nil then
		return later()
	end
	return a
end

---------------------------------------------------------------------------------------------
-- Ranges

function V.step(by: number): number
	if by == 0 then
		stop("A range's step can't be 0: it would never get anywhere. Step by another number, like `by 1` or `by -1`.")
	end
	return by
end

-- Whether x is one of the whole numbers from `from` to `to`, counting by `by`.
function V.within(x: number, from: number, to: number, by: number): boolean
	V.step(by)
	if x ~= math.floor(x) then
		return false
	end
	if by > 0 then
		return x >= from and x <= to and (x - from) % by == 0
	end
	return x <= from and x >= to and (from - x) % -by == 0
end

---------------------------------------------------------------------------------------------
-- Values as text

-- An int as text: every digit, never an exponent. Below 1e15 either way, a whole number has
-- the very same digits from `tostring`, which is about four times quicker (0.32); bigger ones,
-- and anything else, take the long way.
@native function V.int_text(n: number?): string
	if n == nil then
		return "nothing"
	end
	if n == 0 then
		return "0" -- never "-0"
	end
	if n < 1e15 and n > -1e15 and n % 1 == 0 then
		return tostring(n)
	end
	return string.format("%.0f", n)
end

local function old_int_text(n: number?): string
	if n == nil then
		return "nothing"
	end
	if n == 0 then
		return "0"
	end
	return string.format("%.0f", n)
end
table.insert(OLD_WAYS, function()
	V.int_text = old_int_text
end)

-- A float as text: up to 15 digits, and always with its point, so it can't be taken for an int
-- (3.0, 0.333333333333333). Very big or very small ones use an exponent: 1.0e+20.
function V.float_text(x: number?): string
	if x == nil then
		return "nothing"
	end
	if x == 0 then
		return "0.0" -- never "-0.0"
	end
	local s = string.format("%.15g", x)
	if string.find(s, ".", 1, true) or string.find(s, "n", 1, true) then
		return s -- already has a point, or is inf or nan
	end
	local e = string.find(s, "e", 1, true)
	if e then
		return string.sub(s, 1, e - 1) .. ".0" .. string.sub(s, e)
	end
	return s .. ".0"
end

function V.bool_text(b: boolean?): string
	if b == nil then
		return "nothing"
	end
	return tostring(b)
end

function V.text(s: string?): string
	if s == nil then
		return "nothing"
	end
	return s
end

-- A value joined into text: no text at all for nothing (or a destroyed module), so
-- "Hi " + name gives "Hi " when there's no name. `print(name)` on its own still shows nothing.
function V.join(as_text, x): string
	if V.gone(x) then
		return ""
	end
	return as_text(x)
end

-- print(…): its values, already text, on one line, split by spaces.
function V.print(...: string)
	write(table.concat({ ... }, " ") .. "\n")
end

---------------------------------------------------------------------------------------------
-- Text tools

-- How many letters: é counts as one.
function V.count(s: string): number
	return utf8.len(s) or #s
end

function V.trim(s: string): string
	return (string.match(s, "^%s*(.-)%s*$"))
end

function V.contains(s: string, part: string): boolean
	return string.find(s, part, 1, true) ~= nil
end

-- Text read as an int: digits, with a - in front for minus. Anything else gives nothing.
function V.read_int(s: string): number?
	if not string.match(s, "^%-?%d+$") then
		return nil
	end
	local n = tonumber(s)
	if n == nil or n > MOST or n < -MOST then
		return nil
	end
	return n + 0 -- "-0" reads as 0
end

-- Text read as a float: digits, with one point between digits if any, and a - for minus.
function V.read_float(s: string): number?
	if string.match(s, "^%-?%d+$") or string.match(s, "^%-?%d+%.%d+$") then
		return tonumber(s)
	end
	return nil
end

function V.decimals(x: number, places: number): string
	if places < 0 or places > 99 then
		stop(
			"decimals takes a number of decimals from 0 to 99, not "
				.. V.int_text(places)
				.. ". Give it one in that range, like `.decimals(2)`."
		)
	end
	local s = string.format("%." .. places .. "f", x)
	if string.match(s, "^%-[0.]+$") then
		s = string.sub(s, 2) -- never "-0.00"
	end
	return s
end

-- A whole number with zeros in front, to at least `width` digits: 7 → "007", -7 → "-007".
function V.padded(x: number, width: number): string
	local digits = V.int_text(math.abs(x))
	if #digits < width then
		digits = string.rep("0", width - #digits) .. digits
	end
	if x < 0 then
		return "-" .. digits
	end
	return digits
end

---------------------------------------------------------------------------------------------
-- bigInt: whole numbers of any size.
--
-- A bigInt is a table of pieces of 7 digits each, the lowest first, with `minus` set when it's
-- below 0. Zero has no pieces. Slower than an int, as the rulebook says, but never wrong.

local PIECE = 10000000 -- 7 digits
local Big = {}

-- Drops pieces of 0 at the top, so every number has one way to be written.
local function tidy(t)
	while #t > 0 and t[#t] == 0 do
		t[#t] = nil
	end
	if #t == 0 then
		t.minus = false
	end
	return t
end

local function make(minus: boolean, pieces)
	pieces.minus = minus
	return setmetatable(tidy(pieces), Big)
end

-- An int made into a bigInt.
function V.big(n: number?)
	if n == nil then
		return nil
	end
	local pieces = {}
	local left = math.abs(n)
	while left > 0 do
		pieces[#pieces + 1] = left % PIECE
		left = left // PIECE
	end
	return make(n < 0, pieces)
end

-- A bigInt written out in the program, from its digits.
function V.big_written(digits: string)
	local pieces = {}
	local last = #digits
	while last >= 1 do
		local first = math.max(1, last - 6)
		pieces[#pieces + 1] = tonumber(string.sub(digits, first, last))
		last = first - 1
	end
	return make(false, pieces)
end

-- Which is bigger, leaving out signs: -1, 0 or 1.
local function compare_sizes(a, b): number
	if #a ~= #b then
		return if #a < #b then -1 else 1
	end
	for i = #a, 1, -1 do
		if a[i] ~= b[i] then
			return if a[i] < b[i] then -1 else 1
		end
	end
	return 0
end

local function add_sizes(a, b)
	local out, carry = {}, 0
	for i = 1, math.max(#a, #b) do
		local sum = (a[i] or 0) + (b[i] or 0) + carry
		out[i] = sum % PIECE
		carry = sum // PIECE
	end
	if carry > 0 then
		out[#out + 1] = carry
	end
	return out
end

-- a's size take b's, when a's is the bigger.
local function take_sizes(a, b)
	local out, borrow = {}, 0
	for i = 1, #a do
		local d = a[i] - (b[i] or 0) - borrow
		if d < 0 then
			d += PIECE
			borrow = 1
		else
			borrow = 0
		end
		out[i] = d
	end
	return tidy(out)
end

local function add_signed(a_minus: boolean, a, b_minus: boolean, b)
	if a_minus == b_minus then
		return make(a_minus, add_sizes(a, b))
	end
	local c = compare_sizes(a, b)
	if c == 0 then
		return make(false, {})
	elseif c > 0 then
		return make(a_minus, take_sizes(a, b))
	end
	return make(b_minus, take_sizes(b, a))
end

function V.big_add(a, b)
	return add_signed(a.minus, a, b.minus, b)
end

function V.big_take(a, b)
	return add_signed(a.minus, a, not b.minus, b)
end

local function times_sizes(a, b)
	local out = {}
	for i = 1, #a + #b do
		out[i] = 0
	end
	for i = 1, #a do
		local carry, ai = 0, a[i]
		for j = 1, #b do
			local sum = out[i + j - 1] + ai * b[j] + carry
			out[i + j - 1] = sum % PIECE
			carry = sum // PIECE
		end
		local k = i + #b
		while carry > 0 do
			local sum = out[k] + carry
			out[k] = sum % PIECE
			carry = sum // PIECE
			k += 1
		end
	end
	return out
end

function V.big_times(a, b)
	return make(a.minus ~= b.minus, times_sizes(a, b))
end

-- A size times a small number (below PIECE).
local function times_small(a, n: number)
	local out, carry = {}, 0
	for i = 1, #a do
		local sum = a[i] * n + carry
		out[i] = sum % PIECE
		carry = sum // PIECE
	end
	if carry > 0 then
		out[#out + 1] = carry
	end
	return tidy(out)
end

-- What's left of a's size after taking b's size out of it as many times as it goes: long
-- division, one piece at a time, finding each piece of the answer by halving.
local function remainder_sizes(a, b)
	local left = {}
	for i = #a, 1, -1 do
		table.insert(left, 1, a[i])
		tidy(left)
		local low, high = 0, PIECE - 1
		while low < high do
			local mid = (low + high + 1) // 2
			if compare_sizes(times_small(b, mid), left) <= 0 then
				low = mid
			else
				high = mid - 1
			end
		end
		if low > 0 then
			left = take_sizes(left, times_small(b, low))
		end
	end
	return left
end

-- The remainder after dividing, with the sign of the number divided by, as for ints.
function V.big_remainder(a, b, message: string)
	if #b == 0 then
		stop(message)
	end
	local left = remainder_sizes(a, b)
	if #left == 0 then
		return make(false, {})
	end
	if a.minus ~= b.minus then
		left = take_sizes(b, left)
	end
	return make(b.minus, left)
end

function V.big_text(a): string
	if a == nil then
		return "nothing"
	end
	if #a == 0 then
		return "0"
	end
	local parts = { string.format("%d", a[#a]) }
	for i = #a - 1, 1, -1 do
		parts[#parts + 1] = string.format("%07d", a[i])
	end
	return (if a.minus then "-" else "") .. table.concat(parts)
end

-- `/` always gives a float, for bigInts too.
function V.big_divide(a, b, message: string): number
	if #b == 0 then
		stop(message)
	end
	return tonumber(V.big_text(a)) / tonumber(V.big_text(b))
end

function V.big_negative(a)
	local pieces = table.clone(a)
	return make(not a.minus, pieces)
end

function V.big_compare(a, b): number
	if a.minus ~= b.minus then
		return if a.minus then -1 else 1
	end
	local c = compare_sizes(a, b)
	return if a.minus then -c else c
end

function V.big_same(a, b): boolean
	if a == nil or b == nil then
		return a == b
	end
	return V.big_compare(a, b) == 0
end

---------------------------------------------------------------------------------------------
-- States

-- A state, from its options' paths in the order written ("ActiveGame", "ActiveGame.Combat").
-- Each option is a table of its own, so `==` is the very same option, and it knows the option
-- it's inside. The state holds each option twice: by its path, to find it, and in order (1, 2,
-- 3…), for loops.
-- Every state, by its name, so an option kept in a `key` can be found again from a save.
V.states = {}

function V.state(name: string, paths: { string })
	local state = {}
	local groups = {}
	for _, path in paths do
		local dot = string.find(path, "%.[^%.]*$")
		if dot then
			groups[string.sub(path, 1, dot - 1)] = true
		end
	end
	for _, path in paths do
		local dot = string.find(path, "%.[^%.]*$")
		local outer = if dot then state[string.sub(path, 1, dot - 1)] else nil
		local group = groups[path] == true
		local option = table.freeze({ state = name, path = path, outer = outer, group = group })
		state[path] = option
		-- A group (an option with options inside it) is never a value, so loops and saves
		-- only find the options a value can be in.
		if not group then
			table.insert(state, option)
		end
	end
	state = table.freeze(state)
	V.states[name] = state
	return state
end

-- `Item.from("Oak")`: the option of a state that text names, by its path, or the one at a
-- place in the order loops go in, counted from 0. Nothing if there's none.
function V.option_from(state, which: string | number)
	local option = state[if type(which) == "number" then which + 1 else which]
	return if option ~= nil and not option.group then option else nil
end

-- Whether `option` is `outer`, or inside it.
function V.inside(option, outer): boolean
	while option ~= nil do
		if option == outer then
			return true
		end
		option = option.outer
	end
	return false
end

-- An option as text: its path from the state, as a `when` names it ("ActiveGame.Combat").
function V.option_text(option): string
	if option == nil then
		return "nothing"
	end
	return option.path
end

---------------------------------------------------------------------------------------------
-- Modules
--
-- A module (`C.Dog`) is a table holding its methods, with `__own`, which gives a new one the
-- fields written in it. A module made from it is a table whose metatable is `C.Dog`, so its
-- methods are found there; `like` sends anything a module hasn't got on to the one it's built
-- on. A destroyed module is emptied and given a metatable that counts it as nothing, so living
-- modules cost nothing extra.

-- `shown` is the name to show when it differs from `name`: in a program made of several files,
-- two files may each have a module of the same name, and one is then known by another inside.
function V.module(name: string, parent: string?, shown: string?)
	local module =
		{ __name = name, __shown = shown or name, __parentname = parent, __gone = false, __module = true }
	module.__index = module
	-- Its static fields' values, which a template used by its name stands for: its methods
	-- are found through it too, so `Goblin.spawnWave()` is a call on it.
	module.__static = setmetatable({}, module)
	return module
end

-- Once every module is made: joins each to the module it's built on.
function V.ready(modules)
	-- Kept so a host can put modules on its things by name (`V.attach`), and its library's
	-- methods filled in by the host (`V.hosted`).
	V.modules = modules
	for _, module in modules do
		local parent = module.__parentname
		if parent then
			module.__parent = modules[parent]
			setmetatable(module, { __index = modules[parent] })
		end
	end
	-- After joining, so a hosted module's methods and fields include those it's built on.
	V.fill_hosted(modules)
end

-- Gives `thing` the fields of `module`, in order: those of the module it's built on first, so
-- its own starting values win. `given` holds the fields given in `new Dog { … }`.
local function own_fields(module, thing, given)
	local parent = rawget(module, "__parent")
	if parent then
		own_fields(parent, thing, given)
	end
	local own = rawget(module, "__own")
	if own then
		own(thing, given)
	end
end

-- A new module made from `module`, with fields set: V.new(C.Dog, "v_name", "Bo"). Its fields
-- are worked out in order (a field given here takes the value given instead), then its
-- `init` runs, then it joins the game.
function V.new(module, ...)
	local thing = setmetatable({}, module)
	local given = nil
	local count = select("#", ...)
	if count > 0 then
		given = {}
		for i = 1, count, 2 do
			local key, value = select(i, ...)
			given[key] = { value }
		end
	end
	own_fields(module, thing, given)
	if given then
		-- A field given that the module only gets with `like` from a module without fields of its own.
		for key, value in given do
			if rawget(thing, key) == nil then
				thing[key] = value[1]
			end
		end
	end
	local init = module.__init
	if init then
		init(thing)
	end
	-- Its links, its place in the frame loop, and `enter` for the option it starts in.
	V.made(thing)
	return thing
end

-- What's being read from a save (saves.luau), by the module being made: each of its parts'
-- own plans, by the part's key. Its parts are made quietly too, from their plans.
local quietly = setmetatable({}, { __mode = "k" })

-- A module read from a save: made from `module` with the fields in `plan.given` (as `new`'s
-- braces give them, each in a table of its own), its parts from `plan.parts` (by key), and
-- its state `plan.state` when there is one. Its `init` doesn't run, and it comes into its
-- option without `enter`, as if it had been in it all along. Fields not given start as
-- written.
function V.new_quiet(module, plan)
	local thing = setmetatable({}, module)
	quietly[thing] = plan.parts or {}
	own_fields(module, thing, plan.given)
	quietly[thing] = nil
	if plan.state ~= nil and rawget(thing, "v_state") ~= nil then
		rawset(thing, "v_state", plan.state)
	end
	V.made(thing, true)
	return thing
end

-- A part of an assembly, `key` its field: made with it, and destroyed with it.
function V.part(owner, module, key)
	local plans = quietly[owner]
	local thing
	if plans then
		thing = V.new_quiet(module, plans[key] or {})
	else
		thing = V.new(module)
	end
	local parts = rawget(owner, "__parts")
	if parts == nil then
		parts = {}
		rawset(owner, "__parts", parts)
	end
	table.insert(parts, thing)
	return thing
end

-- Whether a value is nothing: nil, or a module that's been destroyed. Arrays ask this too: a
-- destroyed module counts as nothing inside an array, so array tools like find, first and
-- count skip it, and never hand it back.
function V.gone(thing): boolean
	return thing == nil or (type(thing) == "table" and thing.__gone == true)
end

-- Whether a value is a module Cas made (not a template held as a kind).
function V.is_module(x): boolean
	if type(x) ~= "table" or rawget(x, "__module") == true then
		return false
	end
	local meta = getmetatable(x)
	return meta ~= nil and rawget(meta, "__module") == true
end

-- A module that mustn't be nothing (or destroyed) here. A module held by a name is asked about
-- in the program's own code instead: `(if b == nil or b.__gone then V.miss("…") else b)`.
function V.m(thing, message: string)
	if thing == nil or thing.__gone then
		stop(message)
	end
	return thing
end

-- `==` between modules: the very same one. Two that are nothing (or destroyed) are the same.
function V.same(a, b): boolean
	local a_gone, b_gone = V.gone(a), V.gone(b)
	if a_gone or b_gone then
		return a_gone and b_gone
	end
	return rawequal(a, b)
end

-- `??` on a module: the fallback when it's nothing or destroyed, worked out only then.
function V.fallback_module(a, later)
	if V.gone(a) then
		return later()
	end
	return a
end

-- `hero like Wizard`: whether it's a Wizard, or built on one.
function V.like(thing, module): boolean
	if V.gone(thing) then
		return false
	end
	local at = getmetatable(thing)
	while at ~= nil do
		if at == module then
			return true
		end
		at = rawget(at, "__parent")
	end
	return false
end

-- `thing like K`, where K holds a kind (a module's template, decision 162): whether it's that
-- module, or built on it. A kind that is nothing can't be asked about.
function V.like_kind(thing, kind, shown: string): boolean
	if kind == nil then
		stop(
			shown
				.. " is nothing, so there's no module to ask about. Give it a module's name first, or ask first: `is "
				.. shown
				.. " != nothing? then { … }`."
		)
	end
	return V.like(thing, kind)
end

-- `thing can Hittable`: whether it has the ability, named by it or a module it's built on.
-- Each module keeps the abilities it names (with those they build on) in `__can`.
function V.can(thing, ability: string): boolean
	if type(thing) ~= "table" or V.gone(thing) then
		return false
	end
	local at = getmetatable(thing)
	while at ~= nil do
		local can = rawget(at, "__can")
		if can and can[ability] then
			return true
		end
		at = rawget(at, "__parent")
	end
	return false
end

-- A module as text: its name, state and fields (`Goblin { state: Calm, hp: 10 }`), or
-- nothing. Shown by `V.show_any`, made in kinds.luau with the rest of showing values.
function V.module_text(thing): string
	if V.gone(thing) then
		return "nothing"
	end
	return V.show_any(thing)
end

-- One of a module's methods kept as a value, ready to call on it. Each remembers its module
-- and method, so an `async` one called later runs as the module's own waiting code.
local bound = setmetatable({}, { __mode = "k" })
function V.bind(thing, key: string)
	local f = function(...)
		return thing[key](thing, ...)
	end
	bound[f] = { thing, key }
	return f
end
V.bound = bound

-- What a destroyed module becomes: anything done with it stops the program.
local gone_kinds = {}
local function gone_kind(name: string)
	local kind = gone_kinds[name]
	if kind == nil then
		local function used(): never
			stop(
				"This "
					.. name
					.. " was destroyed, so it counts as nothing and can't be used. Ask before using it: `is … != nothing? then { … }`."
			)
		end
		kind = {
			__index = function(_, key)
				if key == "__gone" then
					return true
				end
				return used()
			end,
			__newindex = used,
		}
		gone_kinds[name] = kind
	end
	return kind
end

-- `destroy goblin;`: it's emptied and counts as nothing from now on, for everything holding it,
-- and its parts go with it. Destroying something already gone does nothing.
-- `ending` is given by `destroy self;`: where the events its own code sent start in the queue.
function V.destroy(thing, ending: number?)
	if V.gone(thing) or rawget(thing, "__destroying") then
		return
	end
	rawset(thing, "__destroying", true)
	-- Events it sent, or that carry it, still waiting are heard first, while it's whole: they
	-- were sent before it went (`send Died(self); destroy self;`), and with `destroy self;`,
	-- every event its code sent, as that code ends. Then `exit` runs for the option it's in,
	-- the innermost first, and what `exit` sent is heard too.
	V.last_words(thing, ending)
	V.leave_all(thing)
	if V.gone(thing) then
		return
	end
	V.last_words(thing)
	if V.gone(thing) then
		return
	end
	-- Its waiting code, timers and tweens stop; its links go with what's emptied below.
	V.unmade(thing)
	-- It leaves every array that holds it, and every grid square holding it holds nothing.
	V.let_go(thing)
	local parts = rawget(thing, "__parts")
	local name = getmetatable(thing).__name
	table.clear(thing)
	setmetatable(thing, gone_kind(name))
	if parts then
		for _, part in parts do
			V.destroy(part)
		end
	end
	-- Links to it are skipped from now on, and tidied away. If it was its own code running,
	-- that code stops here.
	V.check_stopped()
end
