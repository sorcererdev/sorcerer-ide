-- Records what Neovim does with the keys of `cases.toml`, in `expected.json` beside it.
--
-- Run it from the repository's root, after a change to `cases.toml`:
--
--     nvim --clean -n --headless -l view/tests/neovim/record.lua
--
-- It reads `cases.toml` and the fixtures, writes `expected.json`, and touches no other file. A
-- second run gives the same file. No test runs it: `view/tests/neovim.rs` reads what it wrote.
--
-- Each case is played in a Neovim of its own. One Neovim for all would carry things from case to
-- case that no command clears, such as the size of the last selection, which `3 V` multiplies.

local FOLDER = 'view/tests/neovim/'
local FIXTURES = 'tests/fixtures/'

-- What a case may have. The last two are for the test alone.
local KEYS_OF_A_CASE = { 'name', 'text', 'file', 'start', 'keys', 'rows', 'differs', 'gives' }

-- The mapping's names of keys that are no single character, as Neovim spells them.
local NAMED_KEYS = {
  ['backspace'] = '<BS>',
  ['ctrl-d'] = '<C-d>',
  ['ctrl-r'] = '<C-r>',
  ['ctrl-u'] = '<C-u>',
  ['enter'] = '<CR>',
  ['escape'] = '<Esc>',
  ['space'] = '<Space>',
  ['tab'] = '<Tab>',
  ['<'] = '<lt>',
}

local function text_of_file(path)
  local file = assert(io.open(path, 'rb'))
  local text = file:read('*a')
  file:close()
  return text
end

-- One value of `cases.toml`: "a string" with escapes, 'a string' without, 3, or [3, 4]. All but the
-- second are written in JSON as they are in TOML.
local function value_of(written)
  return written:match("^'([^']*)'$") or vim.json.decode(written)
end

-- The tables of `cases.toml`, in its order.
local function cases_of(toml)
  local cases = {}
  for line in vim.gsplit(toml, '\n', { plain = true }) do
    if line == '[[case]]' then
      table.insert(cases, { start = { 1, 0 } })
    elseif line ~= '' and not vim.startswith(line, '#') then
      local key, written = line:match('^(%l+) = (.+)$')
      local is_understood = #cases > 0 and vim.tbl_contains(KEYS_OF_A_CASE, key)
      assert(is_understood, 'cases.toml: this line is not understood: ' .. line)
      cases[#cases][key] = value_of(written)
    end
  end
  return cases
end

-- `3 ctrl-d` as Neovim spells it: `3<C-d>`.
local function in_neovims_spelling(keys)
  local spelled = vim.tbl_map(function(key)
    assert(NAMED_KEYS[key] or vim.fn.strchars(key) == 1, 'no such key: ' .. key)
    return NAMED_KEYS[key] or key
  end, vim.split(keys, ' ', { plain = true }))
  return table.concat(spelled)
end

-- The lines of a text. A last line end has no empty line after it.
local function lines_of(text)
  local lines = vim.split(text, '\n', { plain = true })
  if lines[#lines] == '' then
    table.remove(lines)
  end
  return lines
end

-- What the Neovim of one case runs: it sets up the buffer, plays the keys and says how things are.
-- Nothing remembers how the text came into the buffer, so no undo takes the text itself away.
-- Lines are not wrapped, as the view does not wrap them: `ctrl-d` counts the rows of the window.
local PLAY = [[
  local lines, start, keys, scroll = ...
  vim.wo.wrap = false
  vim.bo.undolevels = -1
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.bo.undolevels = 1000
  vim.fn.setreg('"', '')
  vim.api.nvim_win_set_cursor(0, start)
  if scroll > 0 then
    vim.wo.scroll = scroll
  end
  vim.api.nvim_feedkeys(vim.api.nvim_replace_termcodes(keys, true, true, true), 'ntx', false)
  local cursor = vim.api.nvim_win_get_cursor(0)
  return {
    line = cursor[1],
    column = cursor[2],
    mode = vim.api.nvim_get_mode().mode,
    register = vim.fn.getreg('"'),
    kind = vim.fn.getregtype('"'),
    text = table.concat(vim.api.nvim_buf_get_lines(0, 0, -1, false), '\n'),
  }
]]

-- What a new Neovim does with the case. `-n` keeps it from leaving a swap file in the home folder.
local function played(case)
  local text = case.text or text_of_file(FIXTURES .. case.file)
  local scroll = math.floor((case.rows or 0) / 2)
  local arguments = { lines_of(text), case.start, in_neovims_spelling(case.keys), scroll }
  local command = { vim.v.progpath, '--clean', '-n', '--headless', '--embed' }
  local neovim = vim.fn.jobstart(command, { rpc = true })
  local result = vim.rpcrequest(neovim, 'nvim_exec_lua', PLAY, arguments)
  vim.fn.jobstop(neovim)
  return result
end

-- A case's line in `expected.json`, its members always in this order.
local function line_of(name, result)
  local form = '    %s: {"line": %d, "column": %d, "mode": %s, "register": %s, "kind": %s, "text": %s}'
  return form:format(
    vim.json.encode(name),
    result.line,
    result.column,
    vim.json.encode(result.mode),
    vim.json.encode(result.register),
    vim.json.encode(result.kind),
    vim.json.encode(result.text)
  )
end

local function expected_json(cases)
  local results = {}
  for _, case in ipairs(cases) do
    assert(not results[case.name], 'two cases have the name ' .. case.name)
    results[case.name] = played(case)
  end
  local names = vim.tbl_keys(results)
  table.sort(names)
  local lines = vim.tbl_map(function(name)
    return line_of(name, results[name])
  end, names)
  local version = vim.json.encode(tostring(vim.version()))
  return ('{\n  "neovim": %s,\n  "cases": {\n%s\n  }\n}\n'):format(
    version,
    table.concat(lines, ',\n')
  )
end

local recorded = expected_json(cases_of(text_of_file(FOLDER .. 'cases.toml')))
local file = assert(io.open(FOLDER .. 'expected.json', 'wb'))
file:write(recorded)
file:close()
