using System;
using System.Collections.Generic;
using Ktory.Core.Ast;

namespace Ktory.Core.Runtime
{
    public partial class KtorySequencer
    {
        private TurnResult? _turn;

        private TurnResult CollectTurn(Action operation)
        {
            EnsureNotExecuting();
            var result = new TurnResult();
            _turn = result;
            try
            {
                operation();
                return result;
            }
            catch (Exception error)
            {
                TraceError(error);
                if (!error.Data.IsReadOnly) error.Data[typeof(TurnResult)] = result;
                throw;
            }
            finally { _turn = null; _lastTracedError = null; }
        }
    }
}
