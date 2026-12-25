using Microsoft.VisualStudio.TestTools.UnitTesting;

namespace Demo
{
    [TestClass]
    public class OtherTest
    {
        [TestMethod]
        public void Eq()
        {
            Assert.IsTrue(Foo.Eq(1, 1));
            Assert.IsFalse(Foo.Eq(1, 2));
        }
    }
}
