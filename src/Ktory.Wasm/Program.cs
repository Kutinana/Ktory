using System;
using System.Threading.Tasks;
using Microsoft.AspNetCore.Components.WebAssembly.Hosting;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.JSInterop;

namespace Ktory.Wasm;

public class Program
{
    public static async Task Main(string[] args)
    {
        var builder = WebAssemblyHostBuilder.CreateDefault(args);
        var host = builder.Build();

        var jsRuntime = host.Services.GetRequiredService<IJSRuntime>();
        var bridgeUrl = await jsRuntime.InvokeAsync<string>("window.__ktoryReaderAssetUrl", "ktory-dotnet-runtime.js");
        await using (var bridge = await jsRuntime.InvokeAsync<IJSObjectReference>("import", bridgeUrl))
        {
            await bridge.InvokeVoidAsync("registerKtoryWasmBridge", DotNetObjectReference.Create(new KtoryWasmBridge()));
        }

        await host.RunAsync();
    }
}
