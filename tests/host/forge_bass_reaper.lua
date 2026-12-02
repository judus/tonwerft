local directory = assert(os.getenv("TONWERFT_REAPER_TEST_DIR"))
local phase = assert(os.getenv("TONWERFT_REAPER_TEST_PHASE"))
local project = directory .. "/Forge Bass.rpp"
local report = assert(io.open(directory .. "/" .. phase .. ".txt", "w"))

local function add_bass(index)
    reaper.InsertTrackAtIndex(index, false)
    local track = assert(reaper.GetTrack(0, index))
    local fx = reaper.TrackFX_AddByName(track, "VST3i: Forge Bass (Tonwerft)", false, -1)
    assert(fx >= 0, "REAPER could not instantiate Forge Bass VST3")
    local ok, name = reaper.TrackFX_GetParamName(track, fx, 0)
    assert(ok and name == "Filter cutoff", name)
    return track, fx
end

local function insert_instruments()
    local static_track, static_fx = add_bass(0)
    assert(reaper.TrackFX_SetParamNormalized(static_track, static_fx, 0, 0.413))
    local track, fx = add_bass(1)
    local env = assert(reaper.GetFXEnvelope(track, fx, 0, true))
    reaper.DeleteEnvelopePointRange(env, -1.0, 20.0)
    assert(reaper.InsertEnvelopePoint(env, 0.0, 0.08, 0, 0.0, false, true))
    assert(reaper.InsertEnvelopePoint(env, 1.0, 0.90, 0, 0.0, false, true))
    assert(reaper.InsertEnvelopePoint(env, 2.0, 0.9, 0, 0.0, false, true))
    reaper.Envelope_SortPoints(env)
    local item = assert(reaper.CreateNewMIDIItemInProj(track, 0, 2.0, false))
    local take = assert(reaper.GetActiveTake(item))
    local start = reaper.MIDI_GetPPQPosFromProjTime(take, 0.05)
    local finish = reaper.MIDI_GetPPQPosFromProjTime(take, 1.8)
    assert(reaper.MIDI_InsertNote(take, false, false, start, finish, 0, 48, 117, false))
    reaper.GetSetProjectInfo_String(0, "RENDER_FILE", directory, true)
    reaper.GetSetProjectInfo_String(0, "RENDER_PATTERN", "Forge Bass render", true)
    reaper.GetSetProjectInfo_String(0, "RENDER_FORMAT", "ZXZhdxAAAQ==", true)
    reaper.GetSetProjectInfo(0, "RENDER_SRATE", 48000, true)
    reaper.GetSetProjectInfo(0, "RENDER_CHANNELS", 2, true)
    reaper.GetSetProjectInfo(0, "RENDER_BOUNDSFLAG", 1, true)
    reaper.OnPlayButton()
end

local function save_project()
    reaper.OnStopButton()
    reaper.Main_SaveProjectEx(0, project, 0)
    local file = assert(io.open(project, "r"))
    file:close()
    report:write("Saved two Forge Bass instances, a MIDI note and cutoff automation.\n")
end

local function verify_project()
    local track = assert(reaper.GetTrack(0, 0))
    local ok, name = reaper.TrackFX_GetFXName(track, 0)
    assert(ok and name:find("VST3i: Forge Bass", 1, true), name)
    assert(not reaper.TrackFX_GetOffline(track, 0), "Plug-in is offline")
    local value = reaper.TrackFX_GetParamNormalized(track, 0, 0)
    assert(math.abs(value - 0.413) < 1e-5, "Unexpected recalled cutoff: " .. value)
    local played = assert(reaper.GetTrack(0, 1))
    local played_ok, played_name = reaper.TrackFX_GetFXName(played, 0)
    assert(played_ok and played_name == name and not reaper.TrackFX_GetOffline(played, 0))
    local env = assert(reaper.GetFXEnvelope(played, 0, 0, false))
    assert(reaper.CountEnvelopePoints(env) == 3, "Cutoff envelope point count changed")
    local found, time, point = reaper.GetEnvelopePoint(env, 1)
    assert(found and math.abs(time - 1.0) < 1e-5 and math.abs(point - 0.9) < 1e-5)
    local take = assert(reaper.GetActiveTake(assert(reaper.GetTrackMediaItem(played, 0))))
    local valid, notes = reaper.MIDI_CountEvts(take)
    assert(valid and notes == 1)
    report:write("Reopened the plug-in with cutoff ", tostring(value), ", MIDI and 3 automation points.\n")
end

local function finish(ok, result)
    report:write(ok and "PASS\n" or (result .. "\n"))
    report:close()
    reaper.Main_OnCommand(40004, 0)
end

if phase == "create" then
    local ok, result = xpcall(insert_instruments, debug.traceback)
    if not ok then
        finish(false, result)
    else
        local ready = reaper.time_precise() + 0.3
        local function wait_for_processing()
            if reaper.time_precise() >= ready then
                finish(xpcall(save_project, debug.traceback))
            else
                reaper.defer(wait_for_processing)
            end
        end
        reaper.defer(wait_for_processing)
    end
else
    assert(phase == "recall")
    finish(xpcall(verify_project, debug.traceback))
end
