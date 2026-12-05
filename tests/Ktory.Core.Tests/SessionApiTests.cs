using System.Reflection;
using Ktory.Core.Runtime;

namespace Ktory.Core.Tests;

public class SessionApiTests
{
    [Fact]
    public void CoreSessionApiDoesNotExposeHostCallbacks()
    {
        const string message = "核心不得回调宿主：改为在操作结果里返回数据，见 docs/ktory-implementation_v1.md §5.2.3";
        const BindingFlags publicMembers = BindingFlags.Public | BindingFlags.Instance | BindingFlags.Static;
        var sequencer = typeof(KtorySequencer);
        var policies = new[] { typeof(PresentationController), typeof(MultiTrackPresentationController), typeof(DisplayLifetimeController) };
        var sessionTypes = sequencer.Assembly.GetTypes()
            .Where(type => type.Namespace == sequencer.Namespace && !policies.Contains(type));
        foreach (var type in sessionTypes)
            foreach (var member in type.GetEvents(publicMembers))
                Assert.Fail($"{message} ({type.Name}.{member.Name})");

        foreach (var method in sequencer.GetMethods(publicMembers))
        {
            Assert.False(ContainsDelegate(method.ReturnType), $"{message} ({method.Name} 返回值)");
            foreach (var parameter in method.GetParameters())
                Assert.False(ContainsDelegate(parameter.ParameterType), $"{message} ({method.Name}.{parameter.Name})");
        }
        foreach (var property in sequencer.GetProperties(publicMembers))
            Assert.False(ContainsDelegate(property.PropertyType), $"{message} ({property.Name})");
    }

    private static bool ContainsDelegate(Type type) => typeof(Delegate).IsAssignableFrom(type) ||
        (type.HasElementType && ContainsDelegate(type.GetElementType()!)) ||
        type.GetGenericArguments().Any(ContainsDelegate);
}
