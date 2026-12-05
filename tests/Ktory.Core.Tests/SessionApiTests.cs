using System.Reflection;
using Ktory.Core.Runtime;

namespace Ktory.Core.Tests;

public class SessionApiTests
{
    [Fact]
    public void CoreSessionApiDoesNotExposeHostCallbacks()
    {
        const string message = "核心不得回调宿主：改为在操作结果里返回数据，见 docs/ktory-implementation_v1.md §5.2.2–5.2.3";
        const BindingFlags publicMembers = BindingFlags.Public | BindingFlags.Instance | BindingFlags.Static | BindingFlags.FlattenHierarchy;
        foreach (var type in typeof(KtorySequencer).Assembly.GetExportedTypes())
        {
            Assert.False(ContainsDelegate(type), $"{message} ({type.Name})");
            foreach (var member in type.GetEvents(publicMembers))
                Assert.Fail($"{message} ({type.Name}.{member.Name})");

            foreach (var method in type.GetMethods(publicMembers))
            {
                Assert.False(ContainsDelegate(method.ReturnType), $"{message} ({type.Name}.{method.Name} 返回值)");
                CheckParameters(method, type);
            }
            foreach (var constructor in type.GetConstructors(publicMembers))
                CheckParameters(constructor, type);
            foreach (var property in type.GetProperties(publicMembers))
                Assert.False(ContainsDelegate(property.PropertyType), $"{message} ({type.Name}.{property.Name})");
            foreach (var field in type.GetFields(publicMembers))
                Assert.False(ContainsDelegate(field.FieldType), $"{message} ({type.Name}.{field.Name})");
        }

        static void CheckParameters(MethodBase method, Type type)
        {
            foreach (var parameter in method.GetParameters())
                Assert.False(ContainsDelegate(parameter.ParameterType), $"{message} ({type.Name}.{method.Name}.{parameter.Name})");
        }
    }

    private static bool ContainsDelegate(Type type) => typeof(Delegate).IsAssignableFrom(type) ||
        (type.HasElementType && ContainsDelegate(type.GetElementType()!)) ||
        type.GetGenericArguments().Any(ContainsDelegate);
}
