---------------------------------------------------------------------------------------------
-- Waiting code (tasks), and where work belongs (scopes).
--
-- Code that can wait runs as a task: a Luau coroutine. The top of the file is the first task;
-- each call to an async method starts another (`await` waits for it), and each `enter` and
-- `exit` runs as one. A task runs straight away until it waits; the frame loop (time.luau)
-- wakes it when its time comes.
--
-- Everything that keeps going (tasks, timers, tweens) belongs to where it was made: a scope.
-- The scopes are the game itself, each module, each option a module is in, and each task.
-- Stopping a scope stops everything in it, so leaving an option stops what was started in it,
-- destroying a module stops all its work, and stopping a task stops what it started. A thing
-- can be in two scopes at once: where it was made, and the module whose code made it.

-- The frame loop's state, shared by this file, react.luau and time.luau.
local W = {}
W.now = 0 -- seconds since the game started
W.seq = 0 -- counts up, so what's made later comes later
W.queue = {} -- events sent, waiting to be heard
W.ready = {} -- tasks that can go on now, since what they awaited has finished
W.timed = {} -- a heap of { due, seq, thing, wait }: timers, and tasks waiting for time
W.conds = {} -- waits for a question to say yes, in the order they began
W.tweens = {} -- tweens sliding, in the order they started
W.updaters = {} -- modules with `update` blocks, in the order they were made
W.tasks = {} -- every task that hasn't finished, as a set
-- Work the engine does (0.37, host.luau's `V.later`): waits the host has answered, in the order
-- it answered them, which go on as the next frame begins; and how many it hasn't answered yet.
W.answers = {}
W.host_waits = 0
V.delta = 0 -- `delta`: the seconds since the last frame
-- Every task gets a coroutine of its own, never a kept one: for the debugger, and for
-- tests/speed.rs's old way (as before 0.31).
V.fresh_tasks = false
-- For tests/speed.rs's old way only: each event's links are copied before it's heard, as
-- before 0.31 (events.luau).
V.copy_heard_links = false

-- What only Cas's extras (reloading's side, `reload.luau`) use from inside the runtime, kept
-- apart from W so the frame loop's own table stays as it is.
local INSIDE = {}

-- Thrown to stop the code running now where it is, when it's been stopped (or its module
-- destroyed). Caught where the piece of code started, never shown.
local STOPPED = table.freeze({})
W.STOPPED = STOPPED

-- Thrown by `quit;`: the program ends, from wherever it is. Caught only by the frame loop.
local QUIT = table.freeze({})
W.QUIT = QUIT
W.quit = false

-- Thrown by `destroy self;` to end the module's own code that's running, out to the code that
-- called into it, where it's caught quietly (`V.guard_own`, `V.own`). Never shown.
local ENDED = table.freeze({})
W.ENDED = ENDED

do
	function W.next_seq(): number
		W.seq += 1
		return W.seq
	end

	-- The Cas line the program is on now, for messages given later.
	function W.line(): number?
		local level = 2
		while true do
			local source, line = debug.info(level, "sl")
			if source == nil then
				return nil
			end
			if V.chunk(source) then
				return line
			end
			level += 1
		end
	end

	-------------------------------------------------------------------------------------------
	-- Scopes

	-- A scope's `kids` (a set) and `owners` (a list), and a task's `awaiters`, are made the
	-- first time something goes in them (0.31): most tasks and option scopes never need them.
	function W.scope()
		return { stopped = false, done = false }
	end

	local game = W.scope()
	W.game = game
	W.here = game -- where the code running now belongs, for what it starts
	W.current = nil -- the task running now, if any
	W.module = nil -- the module whose code is running now, if any
	-- The module whose own method is running now, in a program that writes `destroy self;`
	-- (`V.guard_own`, `V.own`): nothing at the start of each piece of code and task.
	W.me = nil
	-- Where in the queue the events sent by `W.me`'s code running now start.
	W.me_mark = 0
	-- How many pieces of code and tasks are running now, one inside another: 0 between frames,
	-- when only the host's own code runs. An event a host sends then is heard at once (see
	-- `V.send_from`, host.luau).
	W.running = 0

	-- Puts `thing` in `scope`.
	function W.adopt(scope, thing)
		if scope == nil then
			return
		end
		local kids = scope.kids
		if kids == nil then
			kids = {}
			scope.kids = kids
		elseif kids[thing] then
			return
		end
		kids[thing] = true
		local owners = thing.owners
		if owners == nil then
			thing.owners = { scope }
		else
			table.insert(owners, scope)
		end
		if scope.stopped then
			W.stop(thing)
		end
	end

	-- Takes `thing` out of every scope it's in.
	local function release(thing)
		local owners = thing.owners
		if owners == nil then
			return
		end
		for _, owner in owners do
			owner.kids[thing] = nil
		end
		table.clear(owners)
	end

	-- A module's own scope, made the first time something belongs to it.
	@native function W.module_scope(m)
		local s = rawget(m, "__scope")
		if s == nil then
			s = W.scope()
			rawset(m, "__scope", s)
		end
		return s
	end

	-- Stops a scope (a task, timer or tween too) and everything in it, for good.
	function W.stop(thing)
		if thing.stopped or thing.done then
			return
		end
		thing.stopped = true
		release(thing)
		local kids = thing.kids
		if kids then
			for kid in kids do
				W.stop(kid)
			end
			table.clear(kids)
		end
		if thing.ended then
			thing.ended(thing)
		end
	end

	-- A task (or tween) has finished: what it started belongs to where it was made from now
	-- on, and code waiting for it goes on.
	function W.finish(thing, value)
		if thing.stopped or thing.done then
			return
		end
		thing.done = true
		thing.value = value
		release(thing)
		local parent = thing.parent
		local kids = thing.kids
		if kids then
			for kid in kids do
				table.remove(kid.owners, table.find(kid.owners, thing) :: number)
				if kid.parent == thing then
					kid.parent = parent
				end
				W.adopt(parent, kid)
			end
			table.clear(kids)
		end
		if thing.ended then
			thing.ended(thing)
		end
	end

	-- Stops the code running now where it is, if it's been stopped or its module destroyed.
	function W.check()
		local t = W.current
		if t and t.stopped then
			error(STOPPED, 0)
		end
		local m = W.module
		if m and V.gone(m) then
			error(STOPPED, 0)
		end
	end

	-------------------------------------------------------------------------------------------
	-- Problems, without `strict;`: a problem stops only the piece of code it happened in (a
	-- method, an `update` for that frame, a timer's block, a linked method, a task), the
	-- message is shown once for each line, and the game carries on. Inside a `try` (counted for
	-- each coroutine), a problem goes on to the `try`, as it always does.

	W.trying = setmetatable({}, { __mode = "k" })

	-- The code running now: its coroutine, or the frame loop's own code outside any.
	local OUTSIDE = {}
	local function running()
		return coroutine.running() or OUTSIDE
	end

	local function trying(): boolean
		return (W.trying[running()] or 0) > 0
	end

	-- For the debugger, which doesn't pause on a problem a `try` catches.
	V.is_trying = trying

	function V.try_in()
		local co = running()
		W.trying[co] = (W.trying[co] or 0) + 1
	end

	function V.try_out()
		local co = running()
		W.trying[co] = (W.trying[co] or 1) - 1
	end

	local function overflow(err): boolean
		return type(err) == "string" and string.find(err, "stack overflow", 1, true) ~= nil
	end

	-- Whether a problem goes on past a piece of code rather than stopping only it.
	function W.passes(err): boolean
		return err == STOPPED or err == QUIT or err == ENDED or V.strict or trying()
	end

	-- Shows a problem while the game carries on, once for each line it happens on.
	local shown = {}
	function V.report(err)
		local text = if type(err) == "string" then err else tostring(err)
		text = string.match(text, "^(.-)\nstack traceback:") or text
		if overflow(text) then
			local at = string.match(text, "^(program%d*:%d+: )") or ""
			text = at
				.. "A method kept calling itself and never stopped, so the program ran out of room. Make sure a question in it leads to a `return` without calling itself again."
		end
		local where = string.match(text, "^(program%d*:%d+):") or text
		if shown[where] then
			return
		end
		shown[where] = true
		if problem then
			problem(text)
		else
			write(text .. "\n")
		end
	end

	-- Warnings (0.36): something went wrong that doesn't stop any code, like `Json.read`
	-- given text that doesn't fit. Shown as problems are, `Warning:` after the file and line
	-- (`program:12: Warning: …`), to the same place, but even with `strict;` nothing stops, and
	-- a `try` doesn't catch it. Each is shown once for each line and message, and at most
	-- MOST_WARNINGS different ones for a line, then a note that no more are shown, so a line
	-- in a loop reading many broken texts doesn't bury everything else.
	local MOST_WARNINGS = 10
	local warned = {}
	local warned_lines = {}
	function V.warn(message: string)
		local at = nil
		local level = 2
		while true do
			local source, line = debug.info(level, "sl")
			if source == nil then
				break
			end
			local chunk = V.chunk(source)
			if chunk then
				at = chunk .. ":" .. line
				break
			end
			level += 1
		end
		local text = if at then at .. ": Warning: " .. message else "Warning: " .. message
		if warned[text] then
			return
		end
		local count = warned_lines[at or ""] or 0
		if count > MOST_WARNINGS then
			return
		end
		warned_lines[at or ""] = count + 1
		warned[text] = true
		if count == MOST_WARNINGS then
			text = (if at then at .. ": " else "")
				.. "Warning: this line has given "
				.. MOST_WARNINGS
				.. " different warnings, so no more from it are shown, to keep the rest in sight."
		end
		if problem then
			problem(text)
		else
			write(text .. "\n")
		end
	end

	-- A method that can't wait, guarded: a problem inside it stops it (it gives back nothing)
	-- and is shown, unless it goes on past it (`strict;`, a `try`, code being stopped, or
	-- `quit;`).
	-- Guarding costs a level of Luau's own calls, which it has far fewer of than calls between
	-- methods: past this many guarded methods inside each other, a method deeper in is part of
	-- the one that called it.
	local MOST_GUARDED = 100
	local guarded = 0
	function V.guard(f)
		return @native function(...)
			if guarded >= MOST_GUARDED then
				return f(...)
			end
			guarded += 1
			local ok, value = pcall(f, ...)
			guarded -= 1
			if ok then
				return value
			end
			-- Running out of room goes on out to the outermost guarded method, so it's shown
			-- once, and only that method stops.
			if W.passes(value) or (overflow(value) and guarded > 0) then
				error(value, 0)
			end
			V.report(value)
			return nil
		end
	end

	-- `destroy self;` (decision 171). Each of the module's own methods that can't wait notes
	-- whose code is running in `W.me` as it runs, in a program that writes `destroy self;`.
	-- Destroyed by its own code, the module's methods running end, out to the code that
	-- called into them (code of another module, the top of the file, a timer), which carries
	-- on. Its own pieces of code (`update`, a timer's block, a linked method) are stopped by
	-- destroying it already, as `destroy` always stops a module's own work.
	-- The events its code sent are heard first, in the order sent, as that code ends here.
	function V.destroy_self(me)
		V.destroy(me, if W.me == me then W.me_mark else nil)
		if W.me == me then
			error(ENDED, 0)
		end
	end

	-- What a method gives back when `destroy self;` ended it, if it's the outermost of its
	-- module's methods running; or the same, handed on to the one that called it.
	-- The outermost one also has the events its code sent heard now, as that code has ended
	-- (those that involve the module were heard as it was destroyed).
	local function ended(me, outer, mark: number)
		if outer == me then
			error(ENDED, 0)
		end
		W.deliver(mark)
		return nil
	end

	-- `V.guard` for a module's own method, noting whose code is running.
	function V.guard_own(f)
		return function(me, ...)
			local outer, outer_mark = W.me, W.me_mark
			W.me = me
			local mark = #W.queue
			if outer ~= me then
				W.me_mark = mark -- where the events sent by its code running now start
			end
			if guarded >= MOST_GUARDED then
				local value = f(me, ...)
				W.me, W.me_mark = outer, outer_mark
				return value
			end
			guarded += 1
			local ok, value = pcall(f, me, ...)
			guarded -= 1
			W.me, W.me_mark = outer, outer_mark
			if ok then
				return value
			end
			if value == ENDED then
				return ended(me, outer, mark)
			end
			if W.passes(value) or (overflow(value) and guarded > 0) then
				error(value, 0)
			end
			V.report(value)
			return nil
		end
	end

	-- With `strict;`, where nothing is guarded: only noting whose code is running.
	function V.own(f)
		return function(me, ...)
			local outer, outer_mark = W.me, W.me_mark
			W.me = me
			local mark = #W.queue
			if outer ~= me then
				W.me_mark = mark -- where the events sent by its code running now start
			end
			local ok, value = pcall(f, me, ...)
			W.me, W.me_mark = outer, outer_mark
			if ok then
				return value
			end
			if value == ENDED then
				return ended(me, outer, mark)
			end
			error(value, 0)
		end
	end

	-- Each file's top of the file, in a program of several files.
	function V.top(f)
		local ok, err = pcall(f)
		if not ok then
			if W.passes(err) then
				error(err, 0)
			end
			V.report(err)
		end
	end

	-- A `lock` worked out from other locks, given its value before single modules are made
	-- (0.48, decision 223): a problem there (dividing by a lock that's 0) is shown as one on
	-- the lock's own line is, `at` ("program2:5"), and stops only this unless `strict;`. The
	-- same problem on its own line later is then the same line's, shown once.
	function V.ready_lock(at: string, f)
		local ok, err = pcall(f)
		if ok then
			return
		end
		if type(err) == "string" then
			err = at .. ": " .. (string.match(err, "^program%d*:%d+: (.*)$") or string.match(err, "^cas:%d+: (.*)$") or err)
		end
		if W.passes(err) then
			error(err, 0)
		end
		V.report(err)
	end

	-- `quit;`
	function V.quit()
		W.quit = true
		error(QUIT, 0)
	end

	-------------------------------------------------------------------------------------------
	-- Pieces: code the runtime runs to its end, which can't wait (an `update`, a timer's block,
	-- a linked method).

	-- The events it sent are heard as it ends, and the code running it stops there if it's
	-- been stopped meanwhile (`W.deliver` and `W.check`, asked here first so the usual case,
	-- nothing sent and nothing stopped, calls neither: 0.31).
	@native function W.piece(module, scope, f, ...)
		local here, mine, me = W.here, W.module, W.me
		W.here, W.module, W.me = scope, module, nil
		local queue = W.queue
		local mark = #queue
		W.running += 1
		local ok, err = pcall(f, ...)
		W.running -= 1
		W.here, W.module, W.me = here, mine, me
		if not ok and err ~= STOPPED and err ~= ENDED then
			if W.passes(err) then
				error(err, 0)
			end
			V.report(err)
		end
		if #queue > mark then
			W.deliver(mark)
		end
		local t = W.current
		if (t and t.stopped) or (mine and V.gone(mine)) then
			W.check()
		end
	end

	-------------------------------------------------------------------------------------------
	-- Tasks

	local Task = { __name = "Task" }
	local NO_AWAITERS = table.freeze({})

	-- Coroutines kept to run tasks again (0.31): making a coroutine for each task cost more
	-- than the task itself when it's an `enter` or `exit` that runs to its end at once. A kept
	-- one runs `worker`, which runs a task, hands back FINISHED and its value, and waits for
	-- the next. A task that goes wrong or is stopped ends its coroutine, which isn't kept.
	-- `worker` calls the task's code straight, as the coroutine made for each task did, so code
	-- inside is just as deep and runs out of room at the same place. Never with
	-- `V.fresh_tasks`: the debugger (whose stepping keeps to the coroutine it started in) and
	-- tests/speed.rs's old way make a new coroutine for each task, as before.
	local FINISHED = table.freeze({})
	-- Given back by a host's method answered later (0.37, host.luau's `V.later`) as it starts
	-- the work: the task stays open, waiting for the host's answer, without its coroutine, which
	-- runs the next task. The answer finishes it (`W.finish`).
	local LATER = table.freeze({})
	W.LATER = LATER
	local MOST_SPARE = 64
	local spare = {}
	@native local function worker(t)
		while true do
			local f, count, arg = t.f, t.count, t.arg
			t.f, t.arg = nil, nil
			local value
			if count == 0 then
				value = f()
			elseif count == 1 then
				value = f(arg)
			else
				value = f(table.unpack(arg, 1, count))
			end
			W.deliver(t.mark)
			t = coroutine.yield(FINISHED, value)
		end
	end

	-- What happens when a task ends, finished or stopped.
	@native local function task_ended(t)
		W.tasks[t] = nil
		local w = t.waiting
		if w ~= nil and w.kind == "host" then
			-- Stopped while waiting for the host's answer: the host is told, so it can drop
			-- the work (host.luau).
			W.host_dropped(w)
		end
		t.waiting = nil
		W.settle(t)
	end

	-- Runs a task from where it is until it waits or ends.
	@native local function run(t, ...)
		if t.stopped or t.done then
			return
		end
		local task, here, mine, me = W.current, W.here, W.module, W.me
		W.current, W.here, W.module, W.me = t, t, t.module, nil
		t.mark = #W.queue
		t.waiting = nil
		W.running += 1
		local co = t.co
		local ok, err, value = coroutine.resume(co, ...)
		W.running -= 1
		W.current, W.here, W.module, W.me = task, here, mine, me
		if ok and err == FINISHED then
			-- Run to its end in a coroutine that's kept: it can run the next task.
			t.co = nil
			if #spare < MOST_SPARE then
				table.insert(spare, co)
			end
			if value == LATER then
				return
			end
			W.finish(t, value)
			return
		end
		if not ok then
			if err == QUIT then
				error(err, 0)
			end
			if err ~= STOPPED and err ~= ENDED then
				local awaiters = t.awaiters or NO_AWAITERS
				local awaited_in_try = false
				for _, w in awaiters do
					if w.task and (W.trying[w.task.co] or 0) > 0 then
						awaited_in_try = true
					end
				end
				if #awaiters == 0 and (V.strict or (t.starting and t.in_try)) then
					-- Started from a `try`, before it first waited: the `try` catches it.
					error(err, 0)
				end
				if #awaiters > 0 and (V.strict or awaited_in_try) then
					-- Code is waiting for this task with `await`: the problem goes to it, where
					-- a `try` can catch it, rather than stopping the game here.
					t.failed = err
					W.deliver(t.mark)
					W.finish(t, nil)
					return
				end
				-- Without `strict;`: only this task stops, and code awaiting it gets nothing.
				V.report(err)
				W.deliver(t.mark)
				W.finish(t, nil)
				return
			end
			-- Stopped where it was: the events it sent first are still heard.
			W.deliver(t.mark)
			W.stop(t)
			return
		end
		if coroutine.status(t.co) == "dead" then
			if err == LATER then
				t.co = nil
				return
			end
			W.finish(t, err)
		end
	end
	W.run = run

	-- Starts `f(…)` as a task belonging to `parent` (and to `module`, if any), running it until
	-- it first waits.
	@native function W.start(parent, module, f, ...)
		local t = setmetatable({
			stopped = false,
			done = false,
			parent = parent,
			module = module,
			mark = 0,
			ended = task_ended,
		}, Task)
		W.adopt(parent, t)
		if module then
			W.adopt(W.module_scope(module), t)
		end
		if t.stopped then
			return t
		end
		local co = if V.fresh_tasks then nil else table.remove(spare)
		if co == nil then
			if V.fresh_tasks then
				co = coroutine.create(function(...)
					local value = f(...)
					W.deliver(t.mark)
					return value
				end)
			else
				co = coroutine.create(worker)
			end
		end
		t.co = co
		-- Started inside a `try`: problems inside it go on to the task, so code awaiting it
		-- can catch them.
		if trying() then
			t.in_try = true
			W.trying[co] = 1
		else
			W.trying[co] = nil
		end
		W.tasks[t] = true
		t.starting = true
		if V.fresh_tasks then
			run(t, ...)
		else
			-- What the task runs, kept on it for `worker` (no closure made for each task).
			local count = select("#", ...)
			t.f, t.count = f, count
			if count == 1 then
				t.arg = ...
			elseif count > 1 then
				t.arg = { ... }
			end
			run(t, t)
		end
		t.starting = false
		return t
	end

	-- The top of the file: the first task. Anything a program does starts here.
	function V.begin(f)
		local ok, err = pcall(function()
			W.start(game, nil, f)
			W.drain()
		end)
		if not ok and err ~= QUIT then
			error(err, 0)
		end
	end

	-- Calling an async method without `await`: it runs alongside, and the call gives its Task.
	-- `owner` is the module whose method it is (then `f` is the method's key), or nothing for
	-- a method at the top of the file (then `f` is the method).
	@native function V.go(owner, f, ...)
		local t
		if owner then
			t = W.start(W.here, owner, function(...)
				return owner[f](owner, ...)
			end, ...)
		else
			t = W.start(W.here, nil, f, ...)
		end
		W.check()
		return t
	end

	-- `base.open()` on an `async` method: the version `f` (from the module it's built on), run
	-- alongside on `owner`, as `V.go` does.
	function V.go_with(owner, f, ...)
		local t = W.start(W.here, owner, function(...)
			return f(owner, ...)
		end, ...)
		W.check()
		return t
	end

	-- Calling an `async` method kept as a value: it runs alongside, as `V.go` does.
	function V.go_value(f, ...)
		local b = V.bound[f]
		if b then
			return V.go(b[1], b[2], ...)
		end
		return V.go(nil, f, ...)
	end

	-- Starts a task in `scope` rather than where the code running now belongs.
	function W.go_in(scope, owner, f, ...)
		local here = W.here
		W.here = scope
		local ok, t = pcall(V.go, owner, f, ...)
		W.here = here
		if not ok then
			error(t, 0)
		end
		return t
	end

	V.check_stopped = W.check

	-- `opening.stop();`
	function V.task_stop(t)
		W.stop(t)
		W.check()
	end

	-------------------------------------------------------------------------------------------
	-- Waiting

	-- The task running now pauses until `w` is met.
	function W.pause(w)
		local t = W.current
		if t == nil then
			V.stop("Only code that can wait can wait here. Put the waiting in an `async` method, and call it.")
		end
		-- The code has finished for now: the events it sent are heard.
		W.deliver(t.mark)
		w.task = t
		w.line = W.line()
		t.waiting = w
		coroutine.yield()
	end

	-- The frame loop's heap of things due at a time: the soonest first, and of two due
	-- together, the one made first. Times a hair apart count as together, so adding 0.2 three
	-- times is due with 0.6.
	@native local function earlier(a, b): boolean
		if math.abs(a[1] - b[1]) > 1e-9 then
			return a[1] < b[1]
		end
		return a[2] < b[2]
	end
	@native function W.push(due: number, seq: number, thing, wait)
		W.push_entry({ due, seq, thing, wait })
	end
	-- Puts an entry `{ due, seq, thing, wait }` in the heap: a new one, or one just taken out
	-- again (an `every` timer's, with its next time), so no new table is made for it (0.31).
	function W.push_entry(entry)
		local heap = W.timed
		local i = #heap + 1
		heap[i] = entry
		while i > 1 do
			local up = i // 2
			if not earlier(heap[i], heap[up]) then
				break
			end
			heap[i], heap[up] = heap[up], heap[i]
			i = up
		end
	end
	@native function W.pop()
		local heap = W.timed
		local top = heap[1]
		local n = #heap
		heap[1] = heap[n]
		heap[n] = nil
		n -= 1
		local i = 1
		while true do
			local l, r, m = 2 * i, 2 * i + 1, i
			if l <= n and earlier(heap[l], heap[m]) then
				m = l
			end
			if r <= n and earlier(heap[r], heap[m]) then
				m = r
			end
			if m == i then
				break
			end
			heap[i], heap[m] = heap[m], heap[i]
			i = m
		end
		return top
	end

	-- `wait 2;`
	@native function V.wait(seconds: number)
		if seconds ~= seconds or seconds < 0 then
			seconds = 0
		end
		local w = { kind = "time" }
		W.push(W.now + seconds, W.next_seq(), W.current, w)
		W.pause(w)
	end

	-- `wait { is hp <= 0? } or after 5;`: goes on at once when the answer is already yes.
	-- `timeless` says the question calls nothing, so only other code can change its answer.
	function V.wait_until(question, limit: number?, timeless: boolean, shown: string)
		if question() then
			return
		end
		local due = nil
		if limit ~= nil then
			due = W.now + math.max(limit, 0)
		end
		local w = {
			kind = "until",
			question = question,
			due = due,
			timeless = timeless and due == nil,
			shown = shown,
			seq = W.next_seq(),
		}
		table.insert(W.conds, w)
		W.pause(w)
	end

	-- Code waiting for `thing` (a task or a tween) goes on if `thing` was the last it needed.
	function W.settle(thing)
		local awaiters = thing.awaiters
		if awaiters == nil then
			return
		end
		for _, w in awaiters do
			if w.task and w.task.waiting == w then
				-- A task that went wrong wakes its awaiters at once, to hand them the problem.
				w.left -= if thing.failed then math.huge else 1
				if w.left <= 0 then
					table.insert(W.ready, w)
				end
			end
		end
		table.clear(awaiters)
	end

	-- Waits for tasks (or tweens) to finish: `need` of them, or all when `need` is nothing.
	local function await_these(things, need: number?)
		local waiting = {}
		for _, thing in things do
			if need == nil and thing.forever and not (thing.done or thing.stopped) then
				V.stop(
					"The tween of "
						.. thing.shown
						.. " slides forever, so waiting for it would never end. Wait for some seconds instead (`wait 2;`), or stop it first (`t.stop();`), or give it a count: `repeat 3`."
				)
			end
			if thing == W.current then
				V.stop(
					"This code waits for its own task to finish, which can only happen once it stops waiting, so it would wait for ever. Wait for another task instead."
				)
			end
			if not (thing.done or thing.stopped) then
				table.insert(waiting, thing)
			end
		end
		local left = if need then need else #waiting
		if left <= 0 or #waiting == 0 then
			return
		end
		local w = { kind = "await", left = left }
		for _, thing in waiting do
			local awaiters = thing.awaiters
			if awaiters == nil then
				thing.awaiters = { w }
			else
				table.insert(awaiters, w)
			end
		end
		W.pause(w)
	end

	-- `await gate.open()`, `await opening` or `await tween …`: gives what it gave back.
	-- A problem in a task that was awaited goes on in the code that awaited it.
	local function hand_on(things)
		for _, thing in things do
			if thing.failed then
				if thing.host_failed then
					-- The host's answer was a failure, or didn't fit (0.37): a problem on the
					-- line of the code waiting for it.
					V.stop(thing.failed)
				end
				error(thing.failed, 0)
			end
		end
	end

	function V.await(thing)
		await_these({ thing })
		hand_on({ thing })
		return thing.value
	end

	-- `await all(a, b)`: until every one has finished. A task that's nothing counts as finished.
	function V.await_all(list)
		local things = {}
		for i = 1, list.n do
			if list[i] ~= nil then
				table.insert(things, list[i])
			end
		end
		await_these(things)
		hand_on(things)
	end

	-- `await first(a, b)`: until one has finished; the others keep going.
	function V.await_first(list)
		local things = {}
		for i = 1, list.n do
			if list[i] ~= nil then
				table.insert(things, list[i])
			end
		end
		for _, thing in things do
			if thing.done or thing.stopped then
				hand_on({ thing })
				return
			end
		end
		await_these(things, 1)
		hand_on(things)
	end

	-- Lets every task that can go on now go on, in the order they became ready.
	@native function W.drain()
		if next(W.ready) == nil then
			return
		end
		local i = 1
		while W.ready[i] do
			local w = W.ready[i]
			i += 1
			if w.task.waiting == w then
				run(w.task)
			end
		end
		table.clear(W.ready)
	end
end
