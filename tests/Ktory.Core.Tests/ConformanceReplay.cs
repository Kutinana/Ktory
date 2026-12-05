using System.Globalization;
using System.Text.Json;
using System.Text.Json.Nodes;
using Ktory.Core.Common;
using Ktory.Core.Parser;
using Ktory.Core.Runtime;

namespace Ktory.Core.Tests;

internal sealed class ConformanceReplay(string root, JsonObject fixture)
{
    private readonly JsonObject _config = fixture["config"]?.AsObject() ?? new JsonObject();
    private readonly Dictionary<string, PresentationToken> _tokens = new(StringComparer.Ordinal);
    private readonly Dictionary<string, string> _snapshots = new(StringComparer.Ordinal);
    private readonly ConformanceFormat _format = new();
    private KtorySequencer? _session;
    private JsonObject? _loadedSource;
    private PresentationController? _single;
    private MultiTrackPresentationController? _multi;
    private DisplayLifetimeController _display = new();

    public JsonElement Run(JsonObject step, string context)
    {
        var operation = RequiredString(step, "op");
        var throws = (string?)step["throws"];
        object? result = null;
        object? error = null;
        TurnResult? turn = null;
        PresentationResult? presentation = null;
        ArgumentException? argumentError = null;
        try
        {
            (result, turn, presentation) = Execute(operation, step);
        }
        catch (Exception exception) when (exception is KtoryException or ArgumentException)
        {
            var category = exception switch
            {
                KtorySnapshotException => "snapshot",
                KtoryInstructionBudgetExceededException => "instructionBudget",
                KtoryControlFlowException => "controlFlow",
                ArgumentException => "argument",
                _ when _session == null || operation == "loadScript" => "syntax",
                _ => "execution"
            };
            Assert.True(throws == category, $"{context}: $.expect.error.category expected {throws ?? "no error"}, got {category}: {exception.Message}");
            turn = TurnResult.FromException(exception);
            presentation = PresentationResult.FromException(exception);
            argumentError = exception as ArgumentException;
            error = ConformanceFormat.Error(exception, category, _session);
        }
        Assert.True(throws == null || error != null, $"{context}: $.expect.error.category expected {throws}, operation succeeded.");

        if ((string?)step["saveToken"] is { } name)
        {
            var token = step["tokenFrom"] switch
            {
                JsonObject reference when (int?)reference["output"] is { } index => turn!.Outputs[index].Token,
                JsonObject reference when (int?)reference["delivery"] is { } index => presentation!.Deliveries[index].Token!.Value,
                null => _session!.CurrentPresentationToken,
                _ => throw new InvalidDataException($"{context}: invalid tokenFrom")
            };
            _tokens.Add(name, token);
        }
        return _format.Normalize(new
        {
            error,
            result,
            turn = ConformanceFormat.Turn(turn, argumentError),
            presentation = ConformanceFormat.Presentation(presentation),
            state = _session == null ? null : ConformanceFormat.State(_session, _single, _multi)
        });
    }

    private (object? Result, TurnResult? Turn, PresentationResult? Presentation) Execute(string operation, JsonObject step)
    {
        if (operation == "lint")
        {
            var source = step.ContainsKey("script") || step.ContainsKey("scriptFile") ? step : _loadedSource ?? fixture;
            return (Lint(source), null, null);
        }
        if (operation == "loadScript")
        {
            Install(step);
            return (null, null, null);
        }
        if (_session == null) Install(fixture);
        var session = _session!;
        var tokenName = (string?)step["token"];
        var token = ResolveToken(tokenName);
        var controllerToken = tokenName == null ? _single?.CurrentPresentationToken ?? token : token;
        var primary = (string?)step["primaryLanguage"];
        var secondary = (string?)step["secondaryLanguage"];
        var delta = (double?)step["delta"] ?? 0;

        switch (operation)
        {
            case "start":
                return (null, session.Start(ValueOrConfig(step, "entry"), ValueOrConfig(step, "primaryLanguage"),
                    ValueOrConfig(step, "secondaryLanguage")), null);
            case "step":
                var id = (long?)step["presentationId"];
                return (null, tokenName == null ? session.Step(id) : session.Step(token), null);
            case "choice":
                var choice = RequiredString(step, "choice");
                return (null, tokenName == null ? session.SubmitChoice(choice, (long?)step["presentationId"]) : session.SubmitChoice(choice, token), null);
            case "break": return (null, tokenName == null ? session.Break() : session.Break(token), null);
            case "setLanguage": return (null, tokenName == null ? session.SetLanguage(primary) : session.SetLanguage(primary, token), null);
            case "setSecondaryLanguage": return (null, tokenName == null ? session.SetSecondaryLanguage(secondary) : session.SetSecondaryLanguage(secondary, token), null);
            case "setLanguages": return (null, tokenName == null ? session.SetLanguageOutput(primary, secondary) : session.SetLanguageOutput(primary, secondary, token), null);
            case "setSectionLanguages":
                var section = RequiredString(step, "section");
                if (primary == null) throw new InvalidDataException("setSectionLanguages requires primaryLanguage.");
                return (null, tokenName == null ? session.SetSectionLanguageOutput(section, primary, secondary) :
                    session.SetSectionLanguageOutput(section, primary, secondary, token), null);
            case "clearSectionLanguages":
                var clear = RequiredString(step, "section");
                return (null, tokenName == null ? session.ClearSectionLanguageOutput(clear) : session.ClearSectionLanguageOutput(clear, token), null);
            case "setVariable": return (null, session.SetVariable(RequiredString(step, "name"), (bool)step["value"]!), null);
            case "updateClocks":
                return (null, step["sourcePositions"]?.AsObject() is { } positions
                    ? session.UpdateClocks(delta, positions.ToDictionary(pair => pair.Key, pair => (double?)pair.Value), token.SessionId)
                    : session.UpdateClocks(delta, token.SessionId), null);
            case "publishClockPosition":
                return (null, session.PublishClockPosition(RequiredString(step, "source"), (double)step["position"]!, token.SessionId), null);
            case "provideEvaluations":
                return (null, session.ProvideEvaluations(token.SessionId, step["answers"]?.AsObject()
                    .ToDictionary(pair => long.Parse(pair.Key, CultureInfo.InvariantCulture), pair => (bool)pair.Value!)), null);
            case "exportSnapshot":
                var snapshot = session.ExportSnapshot();
                _snapshots.Add(RequiredString(step, "name"), snapshot);
                return (new { snapshot = ConformanceFormat.Snapshot(snapshot) }, null, null);
            case "restoreSnapshot":
                var restored = session.RestoreSnapshot((string?)step["snapshotJson"] ?? _snapshots[RequiredString(step, "name")]);
                return (new { restored.ScriptChanged }, restored.Turn, null);
            case "invalidateSession": return (null, session.InvalidateSession(), null);
            case "releaseOutput": return (null, session.ReleaseOutput(token), null);
            case "setupPresentation": return (null, null, _multi?.Synchronize() ?? Single.SetupForCurrentBeat());
            case "preparePresentation": return (null, null, Multi.PrepareCurrentPresentation());
            case "update": return (null, null, _multi == null
                ? tokenName == null ? Single.Update(delta) : Single.Update(delta, token)
                : tokenName == null ? _multi.Update(delta) : _multi.UpdatePresentation(delta, token));
            case "notifyPrintingFinished": return (null, null, _multi?.NotifyPrintingFinished(token) ?? Single.NotifyPrintingFinished(controllerToken));
            case "handleUserClick": return (null, null, _multi?.HandleUserClick(token) ?? Single.HandleUserClick(controllerToken));
            case "requestAdvance": return (null, null, Single.RequestAdvance(controllerToken));
            case "refreshPresentationLanguage":
                var secondaryOnly = (bool?)step["secondaryOnly"] ?? false;
                var complete = (bool?)step["completePrinting"] ?? true;
                return (null, null, _multi == null
                    ? secondaryOnly ? Single.RefreshSecondaryLanguage() : Single.RefreshLanguage(complete)
                    : _multi.RefreshLanguage(secondaryOnly, complete));
            case "showDisplay":
                var payload = session.GetPresentation(token)?.Payload ?? throw new InvalidDataException("showDisplay requires an active payload for the token.");
                return (null, null, _display.Show(payload, token));
            case "finishDisplayPrinting": return (null, null, _display.NotifyPrintingFinished(token));
            case "updateDisplay": return (null, null, _display.Update(delta));
            case "clearDisplay": return (null, null, _display.Clear());
            default: throw new InvalidDataException($"Unknown conformance operation '{operation}'.");
        }
    }

    private PresentationController Single => _single ?? throw new InvalidDataException("Operation requires single presentation mode.");
    private MultiTrackPresentationController Multi => _multi ?? throw new InvalidDataException("Operation requires multi presentation mode.");

    private PresentationToken ResolveToken(string? name) => name is null or "current"
        ? _session!.CurrentPresentationToken : _tokens[name];

    private string? ValueOrConfig(JsonObject step, string name) => (string?)(step.ContainsKey(name) ? step[name] : _config[name]);

    private void Install(JsonObject source)
    {
        var session = new KtorySequencer(KtoryParser.Parse(ReadSource(source, "script", "scriptFile")))
        {
            ConditionMode = (string?)_config["conditionMode"] switch
            {
                null or "askHost" => UnknownConditionMode.AskHost,
                "treatUnknownAsFalse" => UnknownConditionMode.TreatUnknownAsFalse,
                "treatUnknownAsTrue" => UnknownConditionMode.TreatUnknownAsTrue,
                var mode => throw new InvalidDataException($"Unknown conditionMode '{mode}'.")
            },
            MaxInstructionBudgetPerAdvance = (int?)_config["instructionBudget"] ?? 10000,
            MaxInstructionBudgetPerBatch = (int?)_config["batchBudget"] ?? 10000,
            MaxActiveLanes = (int?)_config["playheadBudget"] ?? 128
        };
        if (_config["variables"] is JsonObject variables)
            foreach (var variable in variables.OrderBy(pair => pair.Key, StringComparer.Ordinal))
                session.SetVariable(variable.Key, (bool)variable.Value!);
        session.SetLanguageOutput((string?)_config["primaryLanguage"], (string?)_config["secondaryLanguage"]);

        var limit = (int?)_config["autoAdvanceBudget"] ?? 64;
        (PresentationController? single, MultiTrackPresentationController? multi) = (string?)_config["presentation"] switch
        {
            null => ((PresentationController?)null, (MultiTrackPresentationController?)null),
            "single" => (new PresentationController(session)
            {
                AutoStepSequencer = (bool?)_config["autoStep"] ?? true,
                MaxAutoAdvancesPerBatch = limit
            }, null),
            "multi" => (null, new MultiTrackPresentationController(session) { MaxAdvancesPerBatch = limit }),
            var mode => throw new InvalidDataException($"Unknown presentation mode '{mode}'.")
        };
        (_single, _multi) = (single, multi);
        _session = session;
        _loadedSource = source;
        _display = new DisplayLifetimeController();
    }

    private object Lint(JsonObject source)
    {
        var declarations = fixture["tagDeclarations"] switch
        {
            JsonObject inline => KtoryTagDeclarations.Parse(ConformanceFormat.Canonicalize(JsonSerializer.SerializeToElement(inline)).ToJsonString()),
            JsonValue file => KtoryTagDeclarations.Parse(ReadRepoFile(file.GetValue<string>(), ".json")),
            null => null,
            _ => throw new InvalidDataException("tagDeclarations must be an object or a path.")
        };
        return new
        {
            diagnostics = KtoryLinter.Analyze(ReadSource(source, "script", "scriptFile"), declarations?.Declarations),
            declarationDiagnostics = declarations?.Errors ?? []
        };
    }

    private string ReadSource(JsonObject source, string inline, string file) => (source[inline], source[file]) switch
    {
        (JsonValue text, null) => text.GetValue<string>(),
        (null, JsonValue path) => ReadRepoFile(path.GetValue<string>(), ".ktr"),
        _ => throw new InvalidDataException($"Specify exactly one of {inline} or {file}.")
    };

    private string ReadRepoFile(string path, string extension)
    {
        if (!(path.StartsWith("samples/", StringComparison.Ordinal) || path.StartsWith("tests/conformance/scripts/", StringComparison.Ordinal)) ||
            path.Split('/').Any(piece => piece is "" or "." or "..") || path.Contains('\\') ||
            !path.EndsWith(extension, StringComparison.Ordinal))
            throw new InvalidDataException($"Invalid conformance input path '{path}'.");
        return File.ReadAllText(Path.Combine(root, path)).Replace("\r\n", "\n", StringComparison.Ordinal);
    }

    private static string RequiredString(JsonObject value, string name) => (string?)value[name]
        ?? throw new InvalidDataException($"Missing conformance input '{name}'.");
}
