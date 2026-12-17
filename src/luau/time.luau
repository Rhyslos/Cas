---------------------------------------------------------------------------------------------
-- Time: timers (`after`, `every`), cooldowns, tweens, and the frame loop that moves them all.
--
-- `V.frame(delta)` is one frame of the game: `cas run` calls it again and again, and an
-- engine calls it once for each frame it draws. In each frame, in this order:
--
-- 1. the clock moves on by `delta`;
-- 2. tweens slide on, so everything after sees where they are now;
-- 3. every `update` runs, for the modules that have one, in the order they were made;
-- 4. timers and code waiting for time whose time has come go on, the soonest first;
-- 5. code waiting for a question (`wait { … }`) goes on if the answer is now yes.
--
-- Code that's waiting for a task goes on as soon as the task finishes. Anything started during
-- a frame first moves in the next one. `V.status()` says whether anything is left to happen.

do
	local EPS = 1e-9

	-------------------------------------------------------------------------------------------
	-- Timers

	local Timer = { __name = "Timer" }

	local function timer_ended(t)
		-- Nothing to do: the frame loop skips a timer that's stopped.
		local _ = t
	end

	local function timer(module, seconds: number, f, every: boolean)
		if seconds ~= seconds or seconds < 0 then
			seconds = 0
		end
		if every and seconds <= 0 then
			V.stop(
				"`every` needs a number of seconds above 0, and it got "
					.. V.float_text(seconds)
					.. ", so it would run again and again without end. Give it more, like `every 0.5 { … }`."
			)
		end
		local t = setmetatable({
			stopped = false,
			done = false,
			every = every,
			seconds = seconds,
			due = W.now + seconds,
			seq = W.next_seq(),
			f = f,
			parent = W.here,
			module = module,
			ended = timer_ended,
		}, Timer)
		W.adopt(W.here, t)
		if module then
			W.adopt(W.module_scope(module), t)
		end
		W.push(t.due, t.seq, t)
		return t
	end

	-- `after 2 { … }`, made by `module`'s code (or nothing at the top of the file).
	function V.after(module, seconds: number, f)
		return timer(module, seconds, f, false)
	end

	-- `every 0.5 { … }`
	function V.every(module, seconds: number, f)
		return timer(module, seconds, f, true)
	end

	-- `spawning.stop();`
	function V.timer_stop(t)
		W.stop(t)
		W.check()
	end

	-- `spawning.left()`: seconds until it next runs, or 0 once it's over.
	function V.timer_left(t): number
		if t.stopped or t.done then
			return 0
		end
		-- Held, its time stands where it was when the hold began.
		local since = t.module and W.held[t.module]
		return math.max(0, t.due - (since or W.now))
	end

	-- A timer's time has come: its block runs, and `every` sets its next time.
	@native local function fire(t, entry)
		W.piece(t.module, t.parent, t.f)
		if t.stopped then
			return
		end
		if t.every then
			t.due += t.seconds
			entry[1] = t.due
			W.push_entry(entry)
		else
			W.finish(t)
		end
	end

	-------------------------------------------------------------------------------------------
	-- Cooldowns: "can go again in 0.3 seconds". A new one starts out ready.

	local Cooldown = { __name = "Cooldown" }

	function V.cooldown(seconds: number)
		if seconds ~= seconds or seconds < 0 then
			seconds = 0
		end
		return setmetatable({ seconds = seconds, ends = -math.huge }, Cooldown)
	end

	@native function V.cooldown_ready(c): boolean
		return W.now >= c.ends - EPS
	end

	function V.cooldown_start(c)
		c.ends = W.now + c.seconds
	end

	function V.cooldown_left(c): number
		return math.max(0, c.ends - W.now)
	end

	-------------------------------------------------------------------------------------------
	-- Springs: a value following a target smoothly, catching up in about `seconds`. A spring
	-- keeps the speed it's going at between frames, so a target that moves gives a smooth
	-- chase, never a jump. It's a critically damped spring (the way Unity's SmoothDamp works):
	-- as quick as it can be without going past the target and back.

	local Spring = { __name = "Spring" }

	function V.spring(seconds: number)
		if seconds ~= seconds or seconds < 0 then
			seconds = 0
		end
		return setmetatable({ seconds = seconds, speed = nil }, Spring)
	end

	-- `cam.reset();`: the spring stops where it is, with no speed left.
	function V.spring_reset(s)
		s.speed = nil
	end

	-- `cam.follow(at, target, delta)`: where `now` gets to after `delta` seconds, for a
	-- number or a vector.
	function V.spring_follow(s, now, target, delta: number, na: string?, nb: string?)
		local number = type(now) == "number"
		local speed = s.speed
		-- A spring that followed something of another kind starts again from rest.
		if number then
			if type(speed) ~= "number" then
				speed = 0
			end
		elseif type(speed) ~= "table" or getmetatable(speed) ~= getmetatable(now) then
			V.vector_missing(now, na, "the spring can't move {}")
			speed = V.vmul(now, 0)
		end
		if delta ~= delta or delta <= 0 then
			s.speed = speed
			return now
		end
		if s.seconds <= 0 then
			if not number then
				V.vector_missing(now, na, "the spring can't move {}")
			end
			s.speed = if number then 0 else V.vmul(now, 0)
			return target
		end
		local omega = 2 / s.seconds
		local x = omega * delta
		local fade = 1 / (1 + x + 0.48 * x * x + 0.235 * x * x * x)
		local out
		if number then
			local change = now - target
			local push = (speed + omega * change) * delta
			speed = (speed - omega * push) * fade
			out = target + (change + push) * fade
			-- Never past the target: there, it stops.
			if (target - now > 0) == (out > target) then
				out, speed = target, 0
			end
		else
			V.vector_missing(now, na, "the spring can't move {}")
			V.vector_missing(target, nb, "the spring can't follow {}")
			local change = V.vsub(now, target)
			local push = V.vmul(V.vadd(speed, V.vmul(change, omega)), delta)
			speed = V.vmul(V.vsub(speed, V.vmul(push, omega)), fade)
			out = V.vadd(target, V.vmul(V.vadd(change, push), fade))
			if V.dot(V.vsub(target, now), V.vsub(out, target)) > 0 then
				out, speed = target, V.vmul(now, 0)
			end
		end
		s.speed = speed
		return out
	end

	-------------------------------------------------------------------------------------------
	-- Tweens

	-- The ways to slide, each taking how far through (0 to 1) to how far along. The usual
	-- formulas: In and Out are cubic, and Bounce, Elastic and Back settle at the end.
	local C1 = 1.70158
	local C3 = C1 + 1
	local C4 = (2 * math.pi) / 3
	local function bounce(x: number): number
		local n, d = 7.5625, 2.75
		if x < 1 / d then
			return n * x * x
		elseif x < 2 / d then
			x -= 1.5 / d
			return n * x * x + 0.75
		elseif x < 2.5 / d then
			x -= 2.25 / d
			return n * x * x + 0.9375
		end
		x -= 2.625 / d
		return n * x * x + 0.984375
	end
	local EASES = {
		Linear = function(x: number): number
			return x
		end,
		In = function(x: number): number
			return x * x * x
		end,
		Out = function(x: number): number
			local u = 1 - x
			return 1 - u * u * u
		end,
		InOut = function(x: number): number
			if x < 0.5 then
				return 4 * x * x * x
			end
			local u = -2 * x + 2
			return 1 - u * u * u / 2
		end,
		Bounce = bounce,
		Elastic = function(x: number): number
			if x <= 0 or x >= 1 then
				return x
			end
			return 2 ^ (-10 * x) * math.sin((x * 10 - 0.75) * C4) + 1
		end,
		Back = function(x: number): number
			local u = x - 1
			return 1 + C3 * u * u * u + C1 * u * u
		end,
	}

	-- `Ease.Out(0.5)`: how far along a way of sliding is, `t` of the way through (kept from 0
	-- to 1).
	function V.ease(name: string, t: number): number
		return EASES[name](math.clamp(t, 0, 1))
	end

	-- A value `along` of the way from `a` to `b`, for each kind of value a tween slides.
	local function clamp01(x: number): number
		return math.clamp(x, 0, 1)
	end
	local BLEND = {
		int = function(a, b, along)
			return math.round(a + (b - a) * along)
		end,
		float = function(a, b, along)
			return a + (b - a) * along
		end,
		vector = function(a, b, along)
			return V.vlerp(a, b, along)
		end,
		-- A rotation turns the short way round, whatever its degrees say.
		rotation = function(a, b, along)
			return V.rot_between(a, b, along)
		end,
		colour = function(a, b, along)
			local function part(x, y)
				return clamp01(x + (y - x) * along)
			end
			return V.colour(part(a.r, b.r), part(a.g, b.g), part(a.b, b.b), part(a.a, b.a))
		end,
	}

	local Tween = { __name = "Tween" }

	-- Which tween slides each value now, by what holds it and its key, so a new one replaces it.
	local sliding = setmetatable({}, { __mode = "k" })

	local function tween_ended(tw)
		local here = sliding[tw.holder]
		if here and here[tw.key] == tw then
			here[tw.key] = nil
		end
		W.settle(tw)
	end

	-- What holds a variable at the top of the file, when it's a Luau local, for `V.tween`.
	V.TOP = {}

	-- A key as text, for naming the way to a value a tween slides.
	function V.key_text(k): string
		if type(k) == "table" and k.path then
			return k.state .. "." .. k.path
		end
		return tostring(k)
	end

	-- `tween hp: 0 over 2 ease Ease.Out;`. The value is `holder[key]`, or for a variable at the
	-- top of the file, read with `get` and set with `set`. `kind` says how to slide it, and
	-- `shown` is how it's written, for messages. It slides `times` times (`math.huge` for
	-- `forever`), and with `back`, each time there and back again. It gives back the tween, for
	-- a `Tween` to keep.
	function V.tween(
		module,
		holder,
		key: string,
		get,
		set,
		to,
		over: number,
		ease: string,
		kind: string,
		shown: string,
		times: number?,
		back: boolean?
	)
		local from
		if get then
			from = get()
		else
			from = holder[key]
		end
		if from == nil then
			V.stop(
				shown
					.. " is nothing, so it can't slide from it. Give it a value first, like `"
					.. shown
					.. ": …;`, or set it straight to where it's going."
			)
		end
		if over ~= over or over < 0 then
			over = 0
		end
		times = times or 1
		if times ~= times or times < 1 then
			V.stop(
				"A tween slides once or more, and the tween of "
					.. shown
					.. " was told to slide "
					.. (if times == math.floor(times :: number) then V.int_text(times :: number) else V.float_text(times :: number))
					.. " times. Give `repeat` 1 or more: `repeat 3`."
			)
		end
		if times ~= math.floor(times) and times ~= math.huge then
			times = math.floor(times)
		end
		if times == math.huge and over <= 0 then
			V.stop(
				shown
					.. " is tweened over 0 seconds forever, which would slide it without end in no time at all. Give it some seconds: `over 0.5`."
			)
		end
		local here = sliding[holder]
		if here == nil then
			here = {}
			sliding[holder] = here
		end
		local old = here[key]
		if old then
			W.stop(old)
		end
		local tw = setmetatable({
			stopped = false,
			done = false,
			holder = holder,
			key = key,
			get = get,
			set = set,
			from = from,
			to = to,
			over = over,
			time = 0,
			-- Each leg is one slide one way: there, or with `back`, there and back in two.
			leg = 1,
			legs = (times :: number) * (if back then 2 else 1),
			back = back == true,
			forever = times == math.huge,
			shown = shown,
			ease = EASES[ease],
			blend = BLEND[kind],
			seq = W.next_seq(),
			parent = W.here,
			module = module,
			ended = tween_ended,
		}, Tween)
		here[key] = tw
		W.adopt(W.here, tw)
		if module then
			W.adopt(W.module_scope(module), tw)
		end
		table.insert(W.tweens, tw)
		return tw
	end

	-- Where a tween is, `along` of the way through its leg: a leg going back plays the slide
	-- backwards, so its easing mirrors the way there.
	local function at_leg(tw, along: number)
		if tw.back and tw.leg % 2 == 0 then
			return tw.blend(tw.from, tw.to, tw.ease(1 - along))
		end
		return tw.blend(tw.from, tw.to, tw.ease(along))
	end

	-- One frame of a tween. One that has arrived is set exactly to where it was going: where
	-- it started, after going back.
	@native local function slide(tw, delta: number)
		if V.gone(tw.holder) then
			W.stop(tw) -- the module it was sliding is gone
			return
		end
		tw.time += delta
		-- A leg that's over hands what's left of the frame on to the next.
		while tw.time >= tw.over - EPS and tw.leg < tw.legs do
			tw.time = math.max(0, tw.time - tw.over)
			tw.leg += 1
		end
		local arrived = tw.leg >= tw.legs and tw.time >= tw.over - EPS
		local value
		if arrived then
			value = if tw.back then tw.from else tw.to
		else
			value = at_leg(tw, tw.time / tw.over)
		end
		if tw.set then
			tw.set(value)
		else
			tw.holder[tw.key] = value
		end
		if arrived then
			W.finish(tw)
		end
	end

	-- `t.stop();`: the tween stops, leaving the value where it's got to.
	function V.tween_stop(tw)
		W.stop(tw)
	end

	-- `t.done()`: whether it's no longer sliding: it arrived, was stopped, or was replaced.
	function V.tween_done(tw): boolean
		return tw.done or tw.stopped
	end

	-------------------------------------------------------------------------------------------
	-- Holding a module still (for hosts, since 0.34): its time stands still. Its `update`
	-- doesn't run, its tweens don't slide, and its timers, waiting code and `wait { … }` don't
	-- come due, until it's let go; then they carry on as if no time had passed for it. It still
	-- hears events, and its methods still run when called.

	-- Each module held, with the time the hold began.
	W.held = setmetatable({}, { __mode = "k" })
	-- Each held module's timers and waiting code that came due while it was held.
	W.parked = setmetatable({}, { __mode = "k" })

	-- Moves `m`'s things due at a time on by `shift` seconds: those in the heap, those parked,
	-- and its time limits on questions; then puts the heap in order again.
	local function shift_times(m, shift: number)
		local entries = W.timed
		for _, item in W.parked[m] or {} do
			table.insert(entries, item)
		end
		W.parked[m] = nil
		W.timed = {}
		for _, item in entries do
			local thing = item[3]
			if thing.module == m then
				item[1] += shift
				if item[4] == nil then
					thing.due = item[1]
				end
			end
			W.push_entry(item)
		end
		for _, w in W.conds do
			if w.due ~= nil and w.task.module == m then
				w.due += shift
			end
		end
	end

	-- `V.hold(m, true)` holds the module `m` still; `V.hold(m, false)` lets it go. Holding one
	-- already held, or letting go of one that isn't, changes nothing.
	function V.hold(m, held: boolean)
		local meta = if type(m) == "table" then getmetatable(m) else nil
		if not (meta and rawget(meta, "__module") == true and rawget(meta, "__static") ~= m) then
			V.stop("`hold` holds one of the program's modules still, and was given something else. Give it a module, like one `Hosted::attach` gave back.")
		end
		if held then
			if W.held[m] == nil then
				W.held[m] = W.now
			end
		else
			local since = W.held[m]
			if since ~= nil then
				W.held[m] = nil
				shift_times(m, W.now - since)
			end
		end
	end

	-- Whether `m` is held still.
	function V.module_held(m): boolean
		return W.held[m] ~= nil
	end

	-------------------------------------------------------------------------------------------
	-- The frame loop

	local frame

	-- For tests only (tests/speed.rs): with `V.old_ways_032()`, each `update` is found and run
	-- through the calls it went through before 0.32.
	local old_update = false
	table.insert(OLD_WAYS, function()
		old_update = true
	end)

	local function tween_over(tw): boolean
		return tw.stopped or tw.done
	end

	-- `list` without those `over` says are over, in the same order: a new list, as before 0.31,
	-- but only when one is over (most frames, none is).
	@native local function still_going(list, over)
		for i = 1, #list do
			if over(list[i]) then
				local kept = table.move(list, 1, i - 1, 1, {})
				for j = i + 1, #list do
					local thing = list[j]
					if not over(thing) then
						table.insert(kept, thing)
					end
				end
				return kept
			end
		end
		return list
	end

	-- One frame of the game, `delta` seconds after the last. After `quit;`, nothing moves.
	function V.frame(delta: number)
		if W.quit then
			return
		end
		local ok, err = pcall(frame, delta)
		if not ok and err ~= W.QUIT then
			error(err, 0)
		end
	end

	@native function frame(delta: number)
		if delta ~= delta or delta < 0 then
			delta = 0
		end
		V.delta = delta
		W.now += delta
		-- Only what was there when the frame began moves in it.
		local cutoff = W.seq

		-- Waiting code the host has answered since the last frame goes on first, in the order
		-- it answered (0.37, host.luau).
		if W.answers[1] ~= nil then
			W.go_on_answered()
		end

		-- Tweens.
		local tweens = W.tweens
		for i = 1, #tweens do
			local tw = tweens[i]
			if not (tw.stopped or tw.done) and tw.seq <= cutoff and not (tw.module and W.held[tw.module]) then
				local ok, err = pcall(slide, tw, delta)
				if not ok then
					if V.strict or err == W.QUIT then
						error(err, 0)
					end
					-- The value it slides can't be reached any more: the tween stops.
					V.report(err)
					W.stop(tw)
				end
			end
		end
		W.tweens = still_going(W.tweens, tween_over)
		W.drain()

		-- `update` blocks. The `update` for a module's option, once found, and its scope are
		-- looked up here, and waiting code is let go on only when there is some (0.32): the same
		-- as `W.update_for`, `W.update_scope` and `W.drain`, without the calls.
		local updaters = W.updaters
		local count = #updaters
		if old_update then
			for i = 1, count do
				local m = updaters[i]
				if not V.gone(m) and not W.held[m] then
					local f, path = W.update_for(m)
					if f then
						W.piece(m, W.update_scope(m, path), f, m)
						W.drain()
					end
				end
			end
		else
			local ready = W.ready
			local no_option = W.no_option
			local held = W.held
			for i = 1, count do
				local m = updaters[i]
				if m.__gone ~= true and not held[m] then
					local f, path
					local cache = rawget(getmetatable(m), "__found")
					local found = cache and cache[rawget(m, "v_state") or no_option]
					if found then
						f, path = found[1], found[2]
					else
						f, path = W.update_for(m)
					end
					if f then
						local scope
						if path then
							scope = W.option_scope(m, path)
						else
							scope = rawget(m, "__scope") or W.module_scope(m)
						end
						W.piece(m, scope, f, m)
						if next(ready) ~= nil then
							W.drain()
						end
					end
				end
			end
		end
		W.updaters = still_going(updaters, V.gone)

		-- Timers, and code waiting for time.
		local heap = W.timed
		while heap[1] and heap[1][1] <= W.now + EPS and heap[1][2] <= cutoff do
			local item = W.pop()
			local thing, wait = item[3], item[4]
			local owner = thing.module
			if owner and W.held[owner] then
				-- Its module is held: it waits, its time standing still, until it's let go.
				local parked = W.parked[owner]
				if parked == nil then
					parked = {}
					W.parked[owner] = parked
				end
				table.insert(parked, item)
			elseif wait == nil then
				if not (thing.stopped or thing.done) then
					fire(thing, item)
				end
			elseif thing.waiting == wait then
				W.run(thing)
			end
			W.drain()
		end

		-- Code waiting for a question to say yes, or for its time limit.
		local conds = W.conds
		-- Nothing waiting is the usual case: then no new list is made.
		if conds[1] ~= nil then
			W.conds = {}
		end
		for _, w in conds do
			local t = w.task
			if t.waiting ~= w then
				continue
			end
			local yes = false
			if t.module and W.held[t.module] then
				-- Held: the question isn't asked, and its time limit stands still.
				table.insert(W.conds, w)
				continue
			end
			if w.seq <= cutoff then
				local ok, answer = pcall(w.question)
				if not ok then
					if V.strict or answer == W.QUIT then
						error(answer, 0)
					end
					-- The question went wrong: the code waiting for it stops.
					V.report(answer)
					W.stop(t)
					continue
				end
				yes = answer or (w.due ~= nil and w.due <= W.now + EPS)
			end
			if yes then
				W.run(t)
				W.drain()
			else
				table.insert(W.conds, w)
			end
		end
	end

	-- Whether anything is left to happen: "busy" while something will, "done" when nothing
	-- can, and "stuck" (with the message) when code is waiting for something nothing left can
	-- bring about.
	function V.status(): (string, string?)
		if W.quit then
			return "quit"
		end
		for _, m in W.updaters do
			if not V.gone(m) and W.update_for(m) then
				return "busy"
			end
		end
		for _, item in W.timed do
			local thing, wait = item[3], item[4]
			if wait == nil and not (thing.stopped or thing.done) then
				return "busy"
			elseif wait ~= nil and thing.waiting == wait then
				return "busy"
			end
		end
		for _, tw in W.tweens do
			if not (tw.stopped or tw.done) then
				return "busy"
			end
		end
		if W.ready[1] then
			return "busy"
		end
		-- Waiting for the host's answers (0.37): the host can still give them.
		if W.host_waits > 0 or W.answers[1] ~= nil then
			return "busy"
		end
		local stuck = nil
		for _, w in W.conds do
			if w.task.waiting == w then
				if not w.timeless then
					return "busy"
				end
				stuck = stuck or w
			end
		end
		local where = function(w)
			return if w.line then "program:" .. w.line .. ": " else ""
		end
		if stuck then
			return "stuck",
				where(stuck)
					.. "This waits for `"
					.. stuck.shown
					.. "`, but nothing is left that could change it: no `update`, timer, tween or other waiting code is running. Make sure something changes it, or give the wait a time limit: `wait { … } or after 5;`."
		end
		for t in W.tasks do
			if t.waiting then
				return "stuck",
					where(t.waiting)
						.. "This waits for work that can never finish: everything still waiting is waiting for something else that's waiting. Give one of them a time limit with `wait { … } or after 5;`, or stop one with `.stop()`."
			end
		end
		return "done"
	end
end
