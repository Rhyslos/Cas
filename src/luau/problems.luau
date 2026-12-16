---------------------------------------------------------------------------------------------
-- Finding problems: what `try` catches, and tests for `cas test`.

-- The message a `try` hands its `error` block: the problem in plain words, without the file
-- and line it happened on. Code being stopped (its module destroyed, its option left) isn't
-- a problem, so it isn't caught: it goes on stopping.
function V.caught(err): string
	if err == W.STOPPED or err == W.QUIT or err == W.ENDED then
		error(err, 0)
	end
	local text = if type(err) == "string" then err else tostring(err)
	text = string.match(text, "^(.-)\nstack traceback:") or text
	text = string.gsub(text, "^program%d*:%d+: ", "")
	-- Names known inside by another name, as written.
	for _, pair in V.renamed do
		local at = 1
		while true do
			local from, to = string.find(text, pair[1], at, true)
			if from == nil then
				break
			end
			text = string.sub(text, 1, from - 1) .. pair[2] .. string.sub(text, to + 1)
			at = from + #pair[2]
		end
	end
	if string.find(text, "stack overflow", 1, true) then
		return "A method kept calling itself and never stopped, so the program ran out of room. Make sure a question in it leads to a `return` without calling itself again."
	end
	return text
end

-- Inside names, with the names as written: { { "helper__enemies", "helper" } }. Only a
-- program made of several files has any.
V.renamed = {}

-- Tests, kept in the order written, to run one at a time with `cas test`.
V.tests = {}

function V.test(name: string, line: number, f)
	table.insert(V.tests, { name = name, line = line, f = f })
end

-- Starts test number `i` (from 1), once the top of the file has run: it runs as waiting code,
-- until it ends or first waits. `V.test_done()` says when it has finished.
function V.start_test(i: number)
	local test = V.tests[i]
	local ok, err = pcall(function()
		V.test_task = W.start(W.game, nil, test.f)
		W.drain()
	end)
	-- `quit;` ends the test's copy of the program; the test has finished.
	if not ok and err ~= W.QUIT then
		error(err, 0)
	end
end

function V.test_done(): boolean
	local t = V.test_task
	return W.quit or t == nil or t.done or t.stopped
end

function V.test_count(): number
	return #V.tests
end
